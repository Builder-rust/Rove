//! Validate the complete ZIP before dispatching independent entries. All
//! workers read the original file handle. They never re-open a user path.
use super::*;
use std::io::{Seek, SeekFrom};
use std::sync::{
    Mutex,
    atomic::{AtomicU64, AtomicUsize},
};
use std::{thread, time::Duration};

/// Absolute-position reads avoid a shared seek cursor. File::try_clone by
/// itself would have a single mutable position shared across threads.
struct Cursor<'a> {
    file: &'a File,
    pos: u64,
    len: u64,
}
impl Read for Cursor<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_read(self.file, bytes, self.pos)?;
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(self.file, bytes, self.pos)?;
        self.pos = self
            .pos
            .checked_add(n as u64)
            .ok_or_else(|| io::Error::other("ZIP offset overflow"))?;
        Ok(n)
    }
}
impl Seek for Cursor<'_> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.pos = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        }
        .ok_or_else(|| io::Error::other("Invalid ZIP offset"))?;
        Ok(self.pos)
    }
}
fn open_member<'a, R: Read + Seek>(
    zip: &'a mut ZipArchive<R>,
    i: usize,
    pass: Option<&str>,
) -> Result<zip::read::ZipFile<'a, R>> {
    if let Some(p) = pass {
        Ok(zip.by_index_decrypt(i, p.as_bytes())?)
    } else {
        Ok(zip.by_index(i)?)
    }
}

pub(super) fn open<R: Read + Seek>(
    file: R,
    left: &std::cell::Cell<u64>,
    budget: Budget,
) -> Result<ZipArchive<BufReader<MetadataReader<'_, R>>>> {
    left.set(budget.mb.min(256) << 18);
    let mut zip = ZipArchive::new(BufReader::new(MetadataReader { file, left }))?;
    ensure!(zip.len() <= 100_000, "Too many entries");
    left.set(u64::MAX);
    zip.validate_header_consistency()
        .context("Inconsistent ZIP records")?;
    Ok(zip)
}

fn catalog<R: Read + Seek>(job: &mut Job, zip: &ZipArchive<R>) -> Result<Vec<usize>> {
    let mut files = Vec::new();
    let mut method = None;
    for i in 0..zip.len() {
        let e = zip.by_index_data(i)?;
        let name = e.name()?.into_owned();
        job.index.insert(&name)?;
        let directory = e.is_dir();
        ensure!(
            e.external_attributes() & 0x400 == 0
                && matches!(
                    e.unix_mode().unwrap_or(0) & 0o170000,
                    0 | 0o100000 | 0o040000
                ),
            "Special ZIP entry rejected"
        );
        ensure!(!directory || e.size() == 0, "ZIP directory contains data");
        job.p.total = job
            .p
            .total
            .checked_add(e.size())
            .context("ZIP size overflow")?;
        ensure!(job.p.total <= job.opt.limit, "Extraction limit exceeded");
        if !directory {
            if e.encrypted() && job.action != Action::List && job.opt.password.is_none() {
                return Err(PasswordError::Required.into());
            }
            files.push(i);
            let code = e.compression();
            if method.is_none() {
                method = Some(code);
                job.p.algorithm = format!("{code:?}");
            } else if method != Some(code) {
                job.p.algorithm = "ZIP · mixed".into();
            }
        }
        job.entries.push(Entry {
            name,
            size: e.size(),
            directory,
        });
        if i % 128 == 0 {
            job.tick()?;
        }
    }
    job.p.entries = job.entries.len();
    // The normalized key index is no longer needed during decoding.
    job.index = Index::default();
    if let Some(tree) = job.root.as_mut() {
        for entry in job.entries.iter().filter(|x| x.directory) {
            ensure!(!job.cancel.load(Ordering::Relaxed), "Cancelled");
            tree.create(&guard::safe(&entry.name)?, true)?;
        }
    }
    Ok(files)
}

fn read_members<R: Read + Seek>(
    job: &mut Job,
    zip: &mut ZipArchive<R>,
    files: Vec<usize>,
) -> Result<()> {
    for i in files {
        let entry = &job.entries[i];
        let size = entry.size;
        job.p.name.clone_from(&entry.name);
        let source = open_member(zip, i, job.opt.password.as_deref())?;
        if let Some(tree) = job.root.as_mut() {
            let dst = tree
                .create(&guard::safe(&entry.name)?, false)?
                .context("Missing output")?;
            job.copy(source, dst, Some(size))?;
        } else {
            job.copy(source, io::sink(), Some(size))?;
        }
    }
    Ok(())
}

pub(super) fn read_numbered(job: &mut Job, reader: impl Read + Seek, budget: Budget) -> Result<()> {
    let left = std::cell::Cell::new(0);
    let mut zip = open(reader, &left, budget)?;
    let files = catalog(job, &zip)?;
    if job.action != Action::List {
        read_members(job, &mut zip, files)?;
    }
    Ok(())
}

pub(super) fn read(job: &mut Job, file: File, budget: Budget) -> Result<()> {
    let left = std::cell::Cell::new(0);
    let mut zip = open(file, &left, budget)?;
    let mut files = catalog(job, &zip)?;
    if job.action == Action::List {
        return Ok(());
    }
    let count = budget
        .fit(2)?
        .min(files.len())
        .min(job.p.total.div_ceil(2 << 20) as usize);
    if count < 2 {
        return read_members(job, &mut zip, files);
    }
    let pass = job.opt.password.as_deref();

    files.sort_unstable_by_key(|i| std::cmp::Reverse(job.entries[*i].size));
    let metadata = zip.metadata();
    let file = zip.into_inner().into_inner().file;
    let len = job.p.archive_bytes;
    let tree = Mutex::new(job.root.take());
    let next = AtomicUsize::new(0);
    let processed = AtomicU64::new(0);
    let current = AtomicUsize::new(files[0]);
    let failed = AtomicBool::new(false);
    let entries = &job.entries;
    let cancel = job.cancel;
    let worker = || -> Result<()> {
        let reader = BufReader::with_capacity(
            64 << 10,
            Cursor {
                file: &file,
                pos: 0,
                len,
            },
        );
        // SAFETY: same open handle as the validated archive, identical length
        // and origin. Each Cursor has a unique offset. No path is resolved here.
        let mut zip = unsafe { ZipArchive::unsafe_new_with_metadata(reader, metadata.clone()) };
        let mut buf = vec![0u8; 128 << 10];
        while let Some(&i) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
            if failed.load(Ordering::Relaxed) {
                return Ok(());
            }
            ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
            let entry = &entries[i];
            let mut source = open_member(&mut zip, i, pass)?;
            let mut dest = match &mut *tree
                .lock()
                .map_err(|_| anyhow::anyhow!("Output lock failure"))?
            {
                Some(tree) => tree.create(&guard::safe(&entry.name)?, false)?,
                None => None,
            };
            let mut left = entry.size;
            loop {
                if failed.load(Ordering::Relaxed) {
                    return Ok(());
                }
                ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
                let n = source.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                left = left
                    .checked_sub(n as u64)
                    .context("ZIP entry larger than declared")?;
                if let Some(out) = dest.as_mut() {
                    out.write_all(&buf[..n])?;
                }
                current.store(i, Ordering::Relaxed);
                processed.fetch_add(n as u64, Ordering::Relaxed);
            }
            ensure!(left == 0, "Truncated ZIP entry");
        }
        Ok(())
    };
    let p = &mut job.p;
    thread::scope(|scope| -> Result<()> {
        let mut threads = vec![];
        for _ in 0..count {
            threads.push(
                thread::Builder::new()
                    .name("zip-reader".into())
                    .spawn_scoped(scope, || {
                        let result = worker();
                        if result.is_err() {
                            failed.store(true, Ordering::Relaxed);
                        }
                        result
                    })?,
            );
        }
        loop {
            p.workers = threads.iter().filter(|h| !h.is_finished()).count();
            p.done = processed.load(Ordering::Relaxed);
            p.name
                .clone_from(&entries[current.load(Ordering::Relaxed)].name);
            (job.notify)(p);
            if p.workers == 0 {
                break;
            }
            thread::sleep(Duration::from_millis(12));
        }
        for t in threads {
            t.join()
                .map_err(|_| anyhow::anyhow!("ZIP worker failed"))??;
        }
        Ok(())
    })?;
    p.workers = count;
    ensure!(p.done == p.total, "Incomplete ZIP stream");
    Ok(())
}
