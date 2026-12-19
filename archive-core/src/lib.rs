pub use adaptive_engine::{Capability, Format, READ_ALIASES, SIZE_UNITS, WRITABLE, parse_size};
use anyhow::{Context, Result, bail, ensure};
pub use archive_formats::PasswordError;

pub fn archive_path(path: &Path) -> Result<PathBuf> {
    Ok(split_zip::entry_point(path)?.unwrap_or_else(|| path.to_owned()))
}
use archive_security::{self as guard, Index};
use std::{
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};
mod detect;
mod split_zip;
mod volumes;
pub use volumes::is_first_volume;
mod rar_read;
mod target;
pub use target::{ZipEstimate, estimate_zip_size};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Create,
    Extract,
    List,
    Test,
}
#[derive(Clone)]
pub struct Options {
    pub mode: String,
    pub threads: usize,
    pub memory_mb: u64,
    pub level: Option<u32>,
    pub dictionary_mib: Option<u32>,
    pub method: String,
    pub solid: bool,
    pub password: Option<String>,
    pub encrypt_names: bool,
    pub comment: Option<String>,
    pub limit: u64,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mode: "smart".into(),
            threads: 0,
            memory_mb: 256,
            level: None,
            dictionary_mib: None,
            method: "auto".into(),
            solid: false,
            password: None,
            encrypt_names: false,
            comment: None,
            limit: 64 << 30,
        }
    }
}
#[derive(Clone, Default, Debug)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub name: String,
    pub algorithm: String,
    pub workers: usize,
    pub archive_bytes: u64,
    pub entries: usize,
}
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub directory: bool,
}
pub struct Report {
    pub entries: Vec<Entry>,
    pub stats: Progress,
}
struct Job<'a> {
    opt: &'a Options,
    cancel: &'a AtomicBool,
    notify: &'a mut dyn FnMut(&Progress),
    p: Progress,
    entries: Vec<Entry>,
    index: Index,
    root: Option<guard::OutputTree>,
    buf: Vec<u8>,
    action: Action,
}
impl Job<'_> {
    fn tick(&mut self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "Cancelled");
        (self.notify)(&self.p);
        ensure!(!self.cancel.load(Ordering::Relaxed), "Cancelled");
        Ok(())
    }
    fn copy(&mut self, mut r: impl Read, mut w: impl Write, expected: Option<u64>) -> Result<()> {
        let mut count = 0;
        loop {
            self.tick()?;
            let n = r.read(&mut self.buf)?;
            if n == 0 {
                break;
            }
            count += n as u64;
            ensure!(
                expected.is_none_or(|x| count <= x),
                "Entry larger than advertised"
            );
            self.p.done = self.p.done.checked_add(n as u64).context("Data overflow")?;
            ensure!(
                self.action == Action::Create || self.p.done <= self.opt.limit,
                "Extraction limit exceeded"
            );
            w.write_all(&self.buf[..n])?;
        }
        ensure!(
            expected.is_none_or(|x| count == x),
            "Truncated entry or changed source"
        );
        w.flush()?;
        Ok(())
    }
    fn receive(
        &mut self,
        name: String,
        size: Option<u64>,
        directory: bool,
        r: impl Read,
    ) -> Result<()> {
        let relative = self.index.insert(&name)?;
        self.p.name = name.clone();
        self.p.entries += 1;
        self.p.total = self
            .p
            .total
            .checked_add(size.unwrap_or_default())
            .context("Size overflow")?;
        ensure!(self.p.total <= self.opt.limit, "Extraction limit exceeded");
        ensure!(
            !directory || size.unwrap_or_default() == 0,
            "Directory has data"
        );
        self.tick()?;
        let start = self.p.done;
        // GZIP, XZ and LZ4 do not guarantee a length in their headers.
        // Count a bounded decode for those streams instead of reporting zero.
        if self.action != Action::List || size.is_none() {
            if let Some(root) = self.root.as_mut() {
                if let Some(file) = root.create(&relative, directory)? {
                    self.copy(r, file, size)?;
                }
            } else if !directory {
                self.copy(r, io::sink(), size)?;
            }
        }
        let observed = self.p.done - start;
        if size.is_none() {
            self.p.total = self
                .p
                .total
                .checked_add(observed)
                .context("Size overflow")?;
        }
        self.entries.push(Entry {
            name,
            size: size.unwrap_or(observed),
            directory,
        });
        Ok(())
    }
}
use adaptive_engine::Plan;
use archive_formats::{Sink, Source};
use resource_manager::Budget;
impl Sink for Job<'_> {
    fn receive(
        &mut self,
        name: String,
        size: Option<u64>,
        directory: bool,
        r: &mut dyn Read,
    ) -> Result<()> {
        Job::receive(self, name, size, directory, r)
    }
    fn progress(&mut self, name: &str, n: usize) -> Result<()> {
        if self.p.name != name {
            self.p.name = name.to_owned();
        }
        self.p.done = self.p.done.checked_add(n as u64).context("Size overflow")?;
        self.tick()
    }
}
fn scan(inputs: &[PathBuf], job: &mut Job, output: &Path) -> Result<Vec<Source>> {
    let mut files = vec![];
    let parent = guard::parent(output)?.canonicalize()?;
    for input in inputs {
        guard::ancestors(input)?;
        let input = input.canonicalize()?;
        ensure!(
            !parent.starts_with(&input),
            "Place archive outside the source directory"
        );
        let base = input.parent().context("Select a folder below drive root")?;
        for entry in walkdir::WalkDir::new(&input)
            .follow_links(false)
            .max_open(16)
        {
            let path = entry?.into_path();
            let m = guard::check(&path)?;
            let name = path
                .strip_prefix(base)?
                .to_str()
                .context("Filename is not Unicode")?
                .replace('\\', "/");
            job.index.insert(&name)?;
            let size = if m.is_dir() { 0 } else { m.len() };
            job.p.total = job.p.total.checked_add(size).context("Size overflow")?;
            files.push(Source {
                path,
                name,
                size,
                dir: m.is_dir(),
            });
            job.tick()?;
        }
    }
    job.p.entries = files.len();
    Ok(files)
}
fn zip_write(
    plan: Plan,
    job: &mut Job,
    files: &[Source],
    out: &mut (impl Write + io::Seek),
) -> Result<()> {
    // Divide larger jobs into contiguous groups, one temporary stream per worker.
    // Workers own their readers and compression state. Only the caller publishes.
    let n = plan.workers.min(files.len());
    if n > 1 && job.p.total >= 1 << 20 && job.opt.password.is_none() {
        return parallel_zip(plan, job, files, out, n);
    }
    let mut zip = ZipWriter::new(BufWriter::new(out));
    if let Some(comment) = &job.opt.comment {
        zip.set_comment(comment.as_str())?;
    }
    for s in files {
        job.p.name = s.name.clone();
        job.tick()?;
        let mut opts = SimpleFileOptions::default().large_file(s.size >= 0xf0000000);
        if s.dir {
            zip.add_directory(format!("{}/", s.name), opts)?;
            continue;
        }
        let mut input = File::open(&s.path)?;
        let level = plan.zip_level(&s.path, s.size, &mut input)?;
        let method = if level == 0 {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        job.p.algorithm = format!("{method:?}");
        opts = opts.compression_method(method);
        if level > 0 {
            opts = opts.compression_level(Some(level as i64));
        }
        if let Some(pass) = &job.opt.password {
            opts = opts.with_aes_encryption(zip::AesMode::Aes256, pass);
        }
        zip.start_file(&s.name, opts)?;
        job.copy(input, &mut zip, Some(s.size))?;
    }
    zip.finish()?.flush()?;
    Ok(())
}

fn rar_write(
    job: &mut Job,
    plan: Plan,
    files: &[Source],
    output: &Path,
    volume: Option<std::num::NonZeroU64>,
) -> Result<Vec<PathBuf>> {
    use rar_rs::{
        ArchiveWriter, CompressionLevel, DictionarySize, EntryWriteOptions, SolidMode, ThreadCount,
        WriterOptions,
    };

    let level = match plan.level {
        0 => CompressionLevel::STORE,
        1 => CompressionLevel::FASTEST,
        2 => CompressionLevel::FAST,
        3 => CompressionLevel::NORMAL,
        4 => CompressionLevel::GOOD,
        _ => CompressionLevel::BEST,
    };
    let mut options = WriterOptions::new()
        .solid_mode(if job.opt.solid {
            SolidMode::Continuous
        } else {
            SolidMode::Disabled
        })
        .thread_count(ThreadCount::try_from(plan.workers)?);
    if let Some(bytes) = volume {
        options = options.volume_size(bytes.get());
    }
    if job.opt.dictionary_mib.is_some() {
        options = options.dictionary_size(DictionarySize::try_from(u64::from(plan.dictionary))?);
    }
    if let Some(password) = job.opt.password.as_deref() {
        options = options
            .password(password)
            .encrypt_headers(job.opt.encrypt_names);
    }
    let paths = if job.opt.solid && level != CompressionLevel::STORE {
        // The batch API sizes the shared RAR5 window from the largest
        // compressed member. Individual adds size it from the first member.
        use rar_rs::WriteEntry;
        use std::sync::{Arc, atomic::AtomicU64};
        use std::time::Duration;

        let options_per_file = EntryWriteOptions::new().compression_level(level);
        let batch: Vec<_> = files
            .iter()
            .map(|source| {
                if source.dir {
                    WriteEntry::Directory {
                        path: &source.path,
                        name: Some(&source.name),
                    }
                } else {
                    WriteEntry::File {
                        path: &source.path,
                        name: Some(&source.name),
                        options: options_per_file,
                    }
                }
            })
            .collect();
        let progress = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let paths = std::thread::scope(|scope| -> Result<Vec<PathBuf>> {
            let worker_progress = progress.clone();
            let worker_stop = stop.clone();
            let worker = std::thread::Builder::new()
                .name("rar-solid-writer".into())
                .spawn_scoped(scope, move || -> Result<Vec<PathBuf>> {
                    let options = options.with_progress(move |done, _| {
                        worker_progress.store(done, Ordering::Relaxed)
                    });
                    let mut writer = ArchiveWriter::create_with(output, options)
                        .context("Could not create RAR archive")?;
                    writer.set_cancel_flag(Some(worker_stop))?;
                    writer
                        .add_batch(&batch)
                        .context("Could not compress solid RAR archive")?;
                    Ok(writer.finish()?.into_volume_paths())
                })?;
            while !worker.is_finished() {
                job.p.done = progress.load(Ordering::Relaxed).min(job.p.total);
                if let Err(error) = job.tick() {
                    stop.store(true, Ordering::Relaxed);
                    let _ = worker.join();
                    return Err(error);
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("RAR compression worker failed"))?
        })?;
        // Check the staged member sizes before reporting completion; the
        // backend's progress callback is advisory and may include retries.
        let reader = rar_read::open(&paths[0], job.opt.password.as_deref())?;
        ensure!(
            reader.entries().count() == files.len(),
            "RAR member count changed during compression"
        );
        for (reference, source) in reader.entries().zip(files) {
            let entry = reference.metadata();
            ensure!(
                entry.size() == source.size && entry.is_dir() == source.dir,
                "Input changed while compressing: {}",
                source.name
            );
        }
        job.p.done = job.p.total;
        paths
    } else {
        let mut writer =
            ArchiveWriter::create_with(output, options).context("Could not create RAR archive")?;
        for source in files {
            job.p.name.clone_from(&source.name);
            job.tick()?;
            let entry = EntryWriteOptions::new().compression_level(level);
            if source.dir {
                writer
                    .add_directory(&source.path, &source.name)
                    .context("Could not add RAR directory")?;
            } else {
                writer
                    .add_path_as(&source.path, &source.name, entry)
                    .context("Could not add RAR file")?;
            }
            job.p.done = job
                .p
                .done
                .checked_add(source.size)
                .context("RAR write size overflow")?;
        }
        writer
            .finish()
            .context("Could not finish RAR archive")?
            .into_volume_paths()
    };
    ensure!(paths.len() <= volumes::MAX_PARTS, "Too many RAR volumes");
    for path in &paths {
        let size = fs::metadata(path)?.len();
        ensure!(
            volume.is_none_or(|bytes| size <= bytes.get()),
            "RAR encoder exceeded the requested volume size"
        );
        job.p.archive_bytes = job
            .p
            .archive_bytes
            .checked_add(size)
            .context("RAR size overflow")?;
    }
    Ok(paths)
}
struct PartReader<'a> {
    file: File,
    cancel: &'a AtomicBool,
}
impl Read for PartReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("Cancelled"));
        }
        self.file.read(buf)
    }
}
impl io::Seek for PartReader<'_> {
    fn seek(&mut self, position: io::SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

fn parallel_zip(
    plan: Plan,
    job: &mut Job,
    files: &[Source],
    out: &mut (impl Write + io::Seek),
    n: usize,
) -> Result<()> {
    use std::{sync::atomic::AtomicU64, thread, time::Duration};
    let opt = job.opt;
    let cancel = job.cancel;
    let progress = AtomicU64::new(0);
    let shared = &progress;
    let mut zip = ZipWriter::new(BufWriter::new(out));
    if let Some(comment) = &job.opt.comment {
        zip.set_comment(comment.as_str())?;
    }
    job.p.algorithm = "ZIP · parallel".into();
    thread::scope(|scope| -> Result<()> {
        let mut handles = vec![];
        for group in files.chunks(files.len().div_ceil(n)) {
            handles.push(scope.spawn(move || -> Result<_> {
                let mut tmp = tempfile::tempfile()?;
                let mut last = 0;
                let mut report = |p: &Progress| {
                    shared.fetch_add(p.done - last, Ordering::Relaxed);
                    last = p.done;
                };
                let mut child = Job {
                    opt,
                    cancel,
                    notify: &mut report,
                    p: Progress::default(),
                    entries: vec![],
                    index: Index::default(),
                    root: None,
                    buf: vec![0; 128 << 10],
                    action: Action::Create,
                };
                zip_write(Plan { workers: 1, ..plan }, &mut child, group, &mut tmp)?;
                child.tick()?;
                Ok(tmp)
            }));
        }
        loop {
            job.p.workers = handles.iter().filter(|h| !h.is_finished()).count();
            job.p.done = progress.load(Ordering::Relaxed);
            job.tick()?;
            if job.p.workers == 0 {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        job.p.workers = 1;
        job.p.name = "Assembling ZIP".into();
        for handle in handles {
            let part = handle
                .join()
                .map_err(|_| anyhow::anyhow!("ZIP worker failed"))??;
            job.tick()?;
            let source = PartReader { file: part, cancel };
            zip.merge_archive(ZipArchive::new(BufReader::new(source))?)?;
        }
        Ok(())
    })?;
    zip.finish()?.flush()?;
    Ok(())
}

// Bound cumulative reads during ZIP directory parsing, before per-entry checks.
struct MetadataReader<'a, R> {
    file: R,
    left: &'a std::cell::Cell<u64>,
}
impl<R: io::Seek> io::Seek for MetadataReader<'_, R> {
    fn seek(&mut self, p: io::SeekFrom) -> io::Result<u64> {
        self.file.seek(p)
    }
}
impl<R: Read> Read for MetadataReader<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let limit = self.left.get();
        if limit == 0 {
            return Err(io::Error::other("ZIP metadata budget exceeded"));
        }
        let count = b.len().min(limit as usize);
        let n = self.file.read(&mut b[..count])?;
        self.left.set(limit - n as u64);
        Ok(n)
    }
}
pub fn run(
    action: Action,
    inputs: &[PathBuf],
    output: Option<&Path>,
    opt: &Options,
    cancel: &AtomicBool,
    mut notify: impl FnMut(&Progress),
) -> Result<Report> {
    run_inner(
        action,
        inputs,
        output,
        opt,
        cancel,
        None,
        false,
        &mut notify,
    )
}

/// Create an archive, optionally testing the staged bytes before publishing it.
/// A failed test or cancellation leaves the destination untouched.
pub fn create(
    inputs: &[PathBuf],
    output: &Path,
    opt: &Options,
    cancel: &AtomicBool,
    verify: bool,
    mut notify: impl FnMut(&Progress),
) -> Result<Report> {
    run_inner(
        Action::Create,
        inputs,
        Some(output),
        opt,
        cancel,
        None,
        verify,
        &mut notify,
    )
}

pub fn modify_zip(
    archive: &Path,
    password: Option<&str>,
    deletes: &[String],
    renames: &[(&str, &str)],
    comment: Option<&[u8]>,
) -> Result<()> {
    let archive = archive_for_edit(archive)?;
    ensure!(
        Format::suffix(&archive, false).is_some_and(|(suffix, _)| suffix == "zip"),
        "Only .zip files can be edited"
    );
    let options = Options {
        password: password.map(str::to_owned),
        ..Options::default()
    };
    let cancel = AtomicBool::new(false);
    run(
        Action::Test,
        std::slice::from_ref(&archive),
        None,
        &options,
        &cancel,
        |_| {},
    )?;
    let budget = Budget::new(options.memory_mb, options.threads, false)?;
    let left = std::cell::Cell::new(0);
    let mut source = zip_read::open(open_archive(&archive)?, &left, budget)?;
    let signed_jar = (0..source.len()).try_fold(false, |signed, i| -> Result<bool> {
        let entry = source.by_index_data(i)?;
        let name = entry.name()?.to_ascii_uppercase();
        Ok(signed
            || name.strip_prefix("META-INF/").is_some_and(|n| {
                n.starts_with("SIG-")
                    || [".SF", ".RSA", ".DSA", ".EC"]
                        .iter()
                        .any(|ext| n.ends_with(ext))
            })
            || name == "ANDROIDMANIFEST.XML")
    })?;
    ensure!(
        !signed_jar
            && !detect::apk_signing_block(
                &open_archive(&archive)?,
                source.central_directory_start()
            )?,
        "Signed application packages cannot be edited"
    );
    let mut temp = tempfile::Builder::new()
        .suffix(".zip")
        .tempfile_in(archive.parent().context("Missing archive parent")?)?;
    let mut names = Index::default();
    let mut retained = Vec::new();
    {
        let mut writer = ZipWriter::new(BufWriter::new(temp.as_file_mut()));
        writer.set_raw_comment(comment.unwrap_or_else(|| source.comment()).into())?;
        for index in 0..source.len() {
            let entry = source.by_index_raw(index)?;
            let old_name = entry.name()?.into_owned();
            if deletes.iter().any(|name| name == &old_name) {
                continue;
            }
            let new_name = renames
                .iter()
                .find_map(|(old, new)| (*old == old_name).then_some(*new));
            let encrypted = entry.encrypted();
            let name = if let Some(name) = new_name {
                let name = if entry.is_dir() {
                    format!("{}/", name.trim_end_matches(['/', '\\']))
                } else {
                    ensure!(
                        !name.ends_with(['/', '\\']),
                        "A file name cannot end with a separator"
                    );
                    name.to_owned()
                };
                names.insert(&name)?;
                writer.raw_copy_file_rename(entry, &name)?;
                name
            } else {
                names.insert(&old_name)?;
                writer.raw_copy_file(entry)?;
                old_name
            };
            retained.push((name, encrypted));
        }
        writer.finish()?.flush()?;
    }
    temp.as_file_mut().sync_all()?;
    {
        let staged = zip_read::open(temp.reopen()?, &left, budget)?;
        ensure!(
            staged.len() == retained.len(),
            "Edited ZIP member count changed"
        );
        for (i, (name, encrypted)) in retained.iter().enumerate() {
            let member = staged.by_index_data(i)?;
            ensure!(
                member.name()?.as_ref() == name && member.encrypted() == *encrypted,
                "Edited ZIP member name or encryption changed"
            );
        }
    }
    let staged = temp.into_temp_path();
    run(
        Action::Test,
        &[staged.to_path_buf()],
        None,
        &options,
        &cancel,
        |_| {},
    )?;
    drop(source);
    staged
        .persist(&archive)
        .context("Could not publish modified ZIP")?;
    Ok(())
}

pub fn modify_rar(
    archive: &Path,
    password: Option<&str>,
    deletes: &[String],
    renames: &[(&str, &str)],
    comment: Option<&[u8]>,
) -> Result<()> {
    use rar_rs::{ArchiveEditor, EditPlan};

    let archive = archive_for_edit(archive)?;
    let mut input = open_archive(&archive)?;
    let reader = rar_read::open(&archive, password)?;
    ensure!(!reader.is_volume_set(), "RAR volumes cannot be edited");
    drop(reader);
    let options = Options {
        password: password.map(str::to_owned),
        ..Options::default()
    };
    let cancel = AtomicBool::new(false);
    let stage = tempfile::tempdir_in(archive.parent().context("Missing archive parent")?)?;
    let staged = stage.path().join("archive.rar");
    {
        let mut output = File::create_new(&staged)?;
        io::copy(&mut input, &mut output)?;
        output.sync_all()?;
    }
    run(
        Action::Test,
        std::slice::from_ref(&staged),
        None,
        &options,
        &cancel,
        |_| {},
    )?;
    let mut editor =
        ArchiveEditor::open_with(&staged, rar_read::open_options(password)).map_err(|error| {
            anyhow::anyhow!(error).context("Could not open RAR archive for editing")
        })?;
    ensure!(
        editor.truncated_family().is_none(),
        "RAR archive is truncated"
    );
    let mut names = Index::default();
    for member in editor.entries() {
        let old = member.metadata().name();
        if !deletes.iter().any(|name| name == old) {
            let new = renames
                .iter()
                .find_map(|(from, to)| (*from == old).then_some(*to));
            names.insert(new.unwrap_or(old))?;
        }
    }
    let mut plan = EditPlan::new();
    for name in deletes {
        let id = editor
            .unique_entry(name)
            .map_err(|error| anyhow::anyhow!(error).context("RAR member not found"))?;
        plan = plan.delete(id);
    }
    for (old_name, new_name) in renames {
        let id = editor
            .unique_entry(old_name)
            .map_err(|error| anyhow::anyhow!(error).context("RAR member not found"))?;
        plan = plan.rename(id, (*new_name).to_owned());
    }
    if let Some(comment) = comment {
        plan = plan.set_comment(comment);
    }
    if plan.is_empty() {
        return Ok(());
    }
    editor
        .apply(plan)
        .map_err(|error| anyhow::anyhow!(error).context("Could not edit RAR archive"))?;
    drop(editor);
    run(
        Action::Test,
        std::slice::from_ref(&staged),
        None,
        &options,
        &cancel,
        |_| {},
    )?;
    drop(input);
    tempfile::TempPath::try_from_path(staged)?
        .persist(&archive)
        .context("Could not publish modified RAR")?;
    Ok(())
}

fn archive_for_edit(archive: &Path) -> Result<PathBuf> {
    guard::ancestors(archive)?;
    ensure!(guard::check(archive)?.is_file(), "Select an archive file");
    archive
        .canonicalize()
        .context("Could not resolve archive path")
}

/// Write native ZIP, RAR5, or 7-Zip volumes using the selected archive's naming rules.
pub fn create_volumes(
    inputs: &[PathBuf],
    output: &Path,
    opt: &Options,
    cancel: &AtomicBool,
    volume_bytes: std::num::NonZeroU64,
    verify: bool,
    mut notify: impl FnMut(&Progress),
) -> Result<Report> {
    run_inner(
        Action::Create,
        inputs,
        Some(output),
        opt,
        cancel,
        Some(volume_bytes),
        verify,
        &mut notify,
    )
}

/// Convert through a bounded extraction tree. The engine validates paths and
/// decoded bytes on input, then tests the new archive before publishing it.
pub fn convert(
    input: &Path,
    output: &Path,
    read_options: &Options,
    cancel: &AtomicBool,
    mut notify: impl FnMut(&Progress),
) -> Result<Report> {
    Format::parse(output)?;
    let stage = tempfile::tempdir_in(guard::parent(output)?)?;
    let payload = stage.path().join("payload");
    run(
        Action::Extract,
        &[input.to_owned()],
        Some(&payload),
        read_options,
        cancel,
        |p| {
            let mut progress = p.clone();
            progress.algorithm = "Reading source".into();
            notify(&progress);
        },
    )?;
    let mut sources = fs::read_dir(&payload)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    sources.sort_unstable();
    ensure!(
        !sources.is_empty(),
        "The source archive has no files or folders to convert"
    );
    let write_options = Options {
        password: None,
        encrypt_names: false,
        ..read_options.clone()
    };
    create(&sources, output, &write_options, cancel, true, notify)
}

pub fn wrong_password(error: &anyhow::Error) -> bool {
    password_error(error) == Some(PasswordError::Incorrect)
}

pub fn password_error(error: &anyhow::Error) -> Option<PasswordError> {
    error.downcast_ref::<PasswordError>().copied().or_else(|| {
        matches!(
            error.downcast_ref::<zip::result::ZipError>(),
            Some(zip::result::ZipError::InvalidPassword)
        )
        .then_some(PasswordError::Incorrect)
    })
}

#[allow(clippy::too_many_arguments)]
fn run_inner(
    action: Action,
    inputs: &[PathBuf],
    output: Option<&Path>,
    opt: &Options,
    cancel: &AtomicBool,
    volume_bytes: Option<std::num::NonZeroU64>,
    verify: bool,
    notify: &mut dyn FnMut(&Progress),
) -> Result<Report> {
    ensure!(!inputs.is_empty(), "Select at least one input");
    let mut job = Job {
        opt,
        cancel,
        notify,
        p: Progress {
            workers: 1,
            ..Default::default()
        },
        entries: vec![],
        index: Index::default(),
        root: None,
        buf: vec![0; 128 * 1024],
        action,
    };
    let dest = || output.context("Select an output");
    let archive = if action == Action::Create {
        dest()?
    } else {
        &inputs[0]
    };
    let budget = Budget::new(opt.memory_mb, opt.threads, opt.mode == "eco")?;
    ensure!(
        opt.password.as_ref().is_none_or(|p| !p.is_empty()),
        "Password cannot be empty"
    );
    if action == Action::Create {
        let format = Format::parse(archive)?;
        if let Some(bytes) = volume_bytes {
            format.validate_volume(bytes)?;
            volumes::check_filesystem(archive, bytes)?;
        }
        ensure!(
            opt.password.is_none() || format.encryption(),
            "This archive format does not support passwords"
        );
        ensure!(
            !opt.encrypt_names || format.solid() && opt.password.is_some(),
            "Encrypting filenames requires 7z or RAR creation with a password"
        );
        ensure!(
            !opt.solid || format.solid(),
            "Solid mode requires 7z or RAR"
        );
        ensure!(
            opt.comment
                .as_ref()
                .is_none_or(|comment| format.comment() && comment.len() <= u16::MAX as usize),
            "Only ZIP supports comments of up to 65,535 UTF-8 bytes"
        );
        job.p.algorithm = format.method().into();
        let encryption = opt
            .password
            .as_deref()
            .filter(|_| format == Format::Seven)
            .map(|password| archive_formats::SevenEncryption {
                password,
                names: opt.encrypt_names,
            });
        let mut files = scan(inputs, &mut job, archive)?;
        if format == Format::Seven && opt.solid {
            // Similar file types benefit from the same LZMA2 history.
            files.sort_by_cached_key(|source| {
                let extension = Path::new(&source.name).extension().unwrap_or_default();
                (
                    !source.dir,
                    extension.to_ascii_lowercase(),
                    source.name.clone(),
                )
            });
        }
        let mut plan = Plan::choose(
            format,
            &opt.mode,
            opt.level,
            &opt.method,
            budget,
            job.p.total,
        )?;
        if let Some(mib) = opt.dictionary_mib {
            plan.set_dictionary(mib)?;
        }
        if format == Format::Rar {
            let archive = output_in_verified_parent(archive)?;
            let _lock = volumes::reserve(&archive)?;
            ensure!(!archive.try_exists()?, "Archive already exists");
            let stage = tempfile::tempdir_in(guard::parent(&archive)?)?;
            let staged = stage
                .path()
                .join(archive.file_name().context("Missing RAR output name")?);
            let volumes = rar_write(&mut job, plan, &files, &staged, volume_bytes)?;
            ensure!(job.p.done == job.p.total, "Input changed while compressing");
            if verify {
                verify_archive(&mut job, |test| rar_read::read(test, &volumes[0], budget))?;
            }
            job.tick()?;
            let moves = volumes
                .into_iter()
                .map(|path| {
                    let to = archive.with_file_name(path.file_name().expect("RAR volume filename"));
                    (path, to)
                })
                .collect();
            volumes::publish(moves, cancel)?;
        } else if let Some(bytes) = volume_bytes {
            if format == Format::Zip {
                split_zip::create(&mut job, plan, &files, archive, bytes, verify)?;
            } else {
                let mut staged = volumes::VolumeWriter::new(archive, bytes)?;
                job.p.workers = plan.workers;
                archive_formats::write(plan, opt.solid, encryption, &files, &mut staged, &mut job)?;
                ensure!(job.p.done == job.p.total, "Input changed while compressing");
                staged.close_current()?;
                job.p.archive_bytes = staged.len();
                if verify {
                    verify_archive(&mut job, |test| {
                        read_volumes(test, staged.reader()?, format, budget)
                    })?;
                }
                job.tick()?;
                staged.publish(cancel)?;
            }
        } else {
            let archive = output_in_verified_parent(archive)?;
            let mut tmp = tempfile::NamedTempFile::new_in(
                archive.parent().context("Missing archive parent")?,
            )?;
            if format == Format::Zip {
                zip_write(plan, &mut job, &files, tmp.as_file_mut())?;
            } else {
                job.p.workers = plan.workers;
                archive_formats::write(
                    plan,
                    opt.solid,
                    encryption,
                    &files,
                    tmp.as_file_mut(),
                    &mut job,
                )?;
            }
            ensure!(job.p.done == job.p.total, "Input changed while compressing");
            tmp.as_file().sync_all()?;
            job.p.archive_bytes = tmp.as_file().metadata()?.len();
            if verify {
                // Reopen the staged file with its own read cursor. Opening
                // normal inputs deliberately denies writable handles on Windows.
                verify_archive(&mut job, |test| {
                    read_entries(test, tmp.reopen()?, format, &archive, budget)
                })?;
            }
            job.tick()?;
            tmp.persist_noclobber(archive)?;
        }
    } else {
        ensure!(inputs.len() == 1, "Select one archive");
        let stage = if action == Action::Extract {
            let tmp = tempfile::tempdir_in(guard::parent(dest()?)?)?;
            job.root = Some(guard::OutputTree::new(tmp.path())?);
            Some(tmp)
        } else {
            None
        };
        if volumes::base(archive)?.is_some() {
            let mut reader = volumes::VolumeReader::from_first(archive)?;
            let format = detect::kind(&mut reader, archive)?;
            job.p.algorithm = format.method().into();
            read_volumes(&mut job, reader, format, budget)?;
        } else {
            let last = split_zip::entry_point(archive)?;
            let archive = last.as_deref().unwrap_or(archive);
            guard::ancestors(archive)?;
            let mut file = open_archive(archive)?;
            job.p.archive_bytes = file.metadata()?.len();
            let detected = detect::kind(&mut file, archive);
            if let Some(reader) = split_zip::probe(archive, &file, last.is_some(), &detected)? {
                job.p.archive_bytes = reader.physical_size;
                zip_read::read_numbered(&mut job, reader, budget)?;
            } else {
                let format = detected?;
                job.p.algorithm = format.method().into();
                read_entries(&mut job, file, format, archive, budget)?;
            }
        }
        job.tick()?;
        if let Some(stage) = stage {
            drop(job.root.take());
            guard::parent(dest()?)?;
            shell::publish(stage.path(), dest()?)?;
        }
    }
    Ok(Report {
        entries: job.entries,
        stats: job.p,
    })
}

fn read_volumes(
    job: &mut Job,
    reader: volumes::VolumeReader,
    format: Format,
    budget: Budget,
) -> Result<()> {
    job.p.archive_bytes = reader.len();
    match format {
        Format::Zip => zip_read::read_numbered(job, reader, budget),
        Format::Seven => read_seven(job, reader, budget),
        _ => bail!("Unsupported numbered archive"),
    }
}

fn output_in_verified_parent(path: &Path) -> Result<PathBuf> {
    // On Windows a canonical parent uses verbatim syntax, including when
    // tempfile hands the name to MoveFileExW for no-clobber publication.
    let parent = guard::parent(path)?.canonicalize()?;
    Ok(parent.join(path.file_name().context("Missing output filename")?))
}

fn open_archive(path: &Path) -> Result<File> {
    guard::check(path)?;
    let mut open = File::options();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        open.share_mode(1);
    }
    Ok(open.open(path)?)
}

fn verify_archive(job: &mut Job<'_>, read: impl FnOnce(&mut Job<'_>) -> Result<()>) -> Result<()> {
    let options = Options {
        limit: job.opt.limit.max(job.p.total),
        ..job.opt.clone()
    };
    let mut progress = job.p.clone();
    progress.algorithm = "Verifying".into();
    progress.done = 0;
    (job.notify)(&progress);
    let mut test = Job {
        opt: &options,
        cancel: job.cancel,
        notify: &mut |p| {
            progress.done = p.done;
            progress.name.clone_from(&p.name);
            (job.notify)(&progress);
        },
        p: Progress {
            archive_bytes: job.p.archive_bytes,
            ..Progress::default()
        },
        entries: vec![],
        index: Index::default(),
        root: None,
        buf: vec![0; 128 * 1024],
        action: Action::Test,
    };
    read(&mut test).context("Archive verification failed")
}

fn read_entries(
    job: &mut Job<'_>,
    file: File,
    format: Format,
    archive: &Path,
    budget: Budget,
) -> Result<()> {
    match format {
        Format::Zip => zip_read::read(job, file, budget)?,
        Format::Seven => read_seven(job, file, budget)?,
        Format::Rar => rar_read::read(job, archive, budget)?,
        Format::Cab => {
            archive_formats::cab_read(file, job.action == Action::List, job.opt.limit, job)?
        }
        _ => detect::unpack_stream(job, file, format, archive, budget)?,
    }
    Ok(())
}

fn read_seven(job: &mut Job<'_>, reader: impl Read + io::Seek, budget: Budget) -> Result<()> {
    archive_formats::seven_read(
        reader,
        budget.mb,
        job.action == Action::List,
        job.opt.password.as_deref(),
        budget.workers,
        job,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() -> Result<()> {
        let t = tempfile::tempdir()?;
        let d = t.path();
        let f = d.join("文件");
        fs::create_dir(&f)?;
        fs::write(f.join("empty"), [])?;
        fs::write(f.join("data"), [42; 8192])?;
        let z = d.join("data.zip");
        let out = d.join("out");
        let go = |a, path: &Path, b: Option<&Path>| {
            run(
                a,
                &[path.to_owned()],
                b,
                &Options::default(),
                &AtomicBool::new(false),
                |_| {},
            )
        };
        go(Action::Create, &f, Some(&z))?;
        assert_eq!(go(Action::List, &z, None)?.entries.len(), 3);
        go(Action::Test, &z, None)?;
        go(Action::Extract, &z, Some(&out))?;
        assert_eq!(fs::read(out.join("文件/data"))?, [42; 8192]);
        assert!(go(Action::Extract, &z, Some(&out)).is_err());
        Ok(())
    }
}

mod shell;
mod zip_read;
pub use shell::{encrypted, extract_here};
