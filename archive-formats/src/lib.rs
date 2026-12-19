//! Container adapters. Paths are data here. Only the core may create output files.
use adaptive_engine::{Format, Plan};
use anyhow::{Context, Result, ensure};
use sevenz_rust2::{
    ArchiveEntry, ArchiveReader, ArchiveWriter, Password, SourceReader,
    encoder_options::{AesEncoderOptions, Lzma2Options},
};
use std::{
    cell::RefCell,
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::PathBuf,
};

mod unix;
pub use unix::{ar_read, cpio_read};

pub struct Source {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub dir: bool,
}
pub trait Sink {
    fn receive(
        &mut self,
        name: String,
        size: Option<u64>,
        directory: bool,
        r: &mut dyn Read,
    ) -> Result<()>;
    fn progress(&mut self, name: &str, n: usize) -> Result<()>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordError {
    Required,
    Incorrect,
}

impl std::fmt::Display for PasswordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Required => "This archive requires a password",
            Self::Incorrect => "The password is incorrect or the encrypted data is damaged",
        })
    }
}

impl std::error::Error for PasswordError {}

#[derive(Clone, Copy)]
pub struct SevenEncryption<'a> {
    pub password: &'a str,
    pub names: bool,
}
// Open one input at a time, including within solid blocks.
struct Input<'a, S> {
    info: &'a Source,
    file: Option<BufReader<File>>,
    left: u64,
    progress: &'a RefCell<&'a mut S>,
}
impl<S: Sink> Read for Input<'_, S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.file.is_none() {
            self.file = Some(BufReader::with_capacity(
                128 << 10,
                File::open(&self.info.path)?,
            ));
        }
        let n = self.file.as_mut().unwrap().read(buf)?;
        if n == 0 {
            self.file = None;
        }
        if (n == 0 && self.left != 0) || n as u64 > self.left {
            return Err(io::Error::other("File size changed"));
        }
        self.left -= n as u64;
        self.progress
            .borrow_mut()
            .progress(&self.info.name, n)
            .map_err(io::Error::other)?;
        Ok(n)
    }
}
pub fn write(
    plan: Plan,
    solid: bool,
    encryption: Option<SevenEncryption<'_>>,
    files: &[Source],
    out: &mut (impl Write + Seek),
    sink: &mut impl Sink,
) -> Result<()> {
    let progress = RefCell::new(sink);
    let input = |s| Input {
        info: s,
        file: None,
        left: s.size,
        progress: &progress,
    };
    let mut w = BufWriter::with_capacity(128 << 10, out);
    match plan.format {
        Format::Seven => {
            let mut a = ArchiveWriter::new(&mut w)?;
            let mut opts = if plan.workers > 1 {
                Lzma2Options::from_level_mt(plan.level, plan.workers as u32, plan.dictionary as u64)
            } else {
                Lzma2Options::from_level(plan.level)
            };
            opts.set_dictionary_size(plan.dictionary);
            let mut methods = Vec::with_capacity(2);
            if let Some(encryption) = encryption {
                methods.push(AesEncoderOptions::new(Password::from(encryption.password)).into());
                a.set_encrypt_header(encryption.names);
            }
            methods.push(opts.into());
            a.set_content_methods(methods);
            for batch in files.chunks(if solid { 256 } else { 1 }) {
                let mut entries = vec![];
                let mut readers = vec![];
                for s in batch {
                    progress.borrow_mut().progress(&s.name, 0)?;
                    if s.dir || s.size == 0 {
                        let mut e = if s.dir {
                            ArchiveEntry::new_directory(&s.name)
                        } else {
                            ArchiveEntry::new_file(&s.name)
                        };
                        e.has_stream = false;
                        a.push_archive_entry(e, None::<io::Empty>)?;
                    } else if solid {
                        entries.push(ArchiveEntry::new_file(&s.name));
                        readers.push(SourceReader::new(input(s)));
                    } else {
                        a.push_archive_entry(ArchiveEntry::new_file(&s.name), Some(input(s)))?;
                    }
                }
                if !entries.is_empty() {
                    a.push_archive_entries(entries, readers)?;
                }
            }
            a.finish()?;
        }
        format if format.tar() => {
            let append = |writer: &mut dyn Write| -> Result<()> {
                let mut t = tar::Builder::new(writer);
                for s in files {
                    progress.borrow_mut().progress(&s.name, 0)?;
                    let mut h = tar::Header::new_gnu();
                    h.set_size(s.size);
                    h.set_mode(if s.dir { 0o755 } else { 0o644 });
                    if s.dir {
                        h.set_entry_type(tar::EntryType::Directory);
                        t.append_data(&mut h, &s.name, io::empty())?;
                    } else {
                        t.append_data(&mut h, &s.name, input(s))?;
                    }
                }
                t.finish()?;
                Ok(())
            };
            if plan.format == Format::Tar {
                append(&mut w)?;
            } else {
                archive_codecs::encode(plan, &mut w, append)?;
            }
        }
        Format::Ar => unix::ar_write(files, &mut w, input)?,
        Format::Cpio => unix::cpio_write(files, &mut w, input)?,
        _ => {
            ensure!(
                files.len() == 1 && !files[0].dir,
                "This format accepts a single file"
            );
            archive_codecs::encode(plan, &mut w, |enc| {
                io::copy(&mut input(&files[0]), enc)?;
                Ok(())
            })?;
        }
    }
    w.flush()?;
    Ok(())
}

pub fn cab_read(
    reader: impl Read + Seek,
    list: bool,
    limit: u64,
    sink: &mut impl Sink,
) -> Result<()> {
    let mut reader = BufReader::new(reader);
    let mut header = [0; 36];
    reader.read_exact(&mut header)?;
    let word = |i| u16::from_le_bytes(header[i..i + 2].try_into().unwrap());
    let dword = |i| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
    ensure!(
        word(30) & !4 == 0 && word(34) == 0,
        "Spanned CAB sets are unsupported"
    );
    let files = word(28);
    ensure!(files <= 4096, "CAB member limit exceeded (4096)");
    let table = u64::from(dword(16));
    let end = u64::from(dword(8));
    ensure!(
        (36..=end).contains(&table) && end == reader.seek(SeekFrom::End(0))?,
        "Invalid CAB size or file table offset"
    );
    reader.seek(SeekFrom::Start(table))?;
    let mut work = 0u64;
    let mut name = Vec::new();
    // The library decodes from the start of a folder for each member. Bound
    // repeated decompression as well as the size of the published payload.
    for _ in 0..files {
        let mut entry = [0; 16];
        reader.read_exact(&mut entry)?;
        let size = u32::from_le_bytes(entry[..4].try_into().unwrap());
        let offset = u32::from_le_bytes(entry[4..8].try_into().unwrap());
        ensure!(
            offset.checked_add(size).is_some(),
            "CAB member offset overflow"
        );
        work += u64::from(offset) + u64::from(size);
        ensure!(work <= limit, "CAB expanded work limit exceeded");
        name.clear();
        (&mut reader).take(4097).read_until(0, &mut name)?;
        ensure!(
            name.last() == Some(&0) && name.len() > 1,
            "Invalid CAB filename"
        );
    }
    reader.rewind()?;
    let mut cabinet = cab::Cabinet::new(reader)?;
    let mut files = Vec::new();
    for folder in cabinet.folder_entries() {
        for file in folder.file_entries() {
            files.push((file.name().to_owned(), u64::from(file.uncompressed_size())));
        }
    }
    for (name, size) in files {
        if list {
            sink.receive(name, Some(size), false, &mut io::empty())?;
        } else {
            let mut reader = cabinet.read_file(&name)?;
            sink.receive(name, Some(size), false, &mut reader)?;
        }
    }
    Ok(())
}

pub fn seven_read(
    f: impl Read + Seek,
    mb: u64,
    list: bool,
    password: Option<&str>,
    threads: usize,
    sink: &mut impl Sink,
) -> Result<()> {
    let mut reader = ArchiveReader::new_with_memory_limit(
        BufReader::new(f),
        password.map_or_else(Password::empty, Password::from),
        (mb * 512) as usize,
    )
    .map_err(seven_error)?;
    reader.set_thread_count(threads as u32);
    let receive = |e: &ArchiveEntry, r: &mut dyn Read, s: &mut _| -> Result<()> {
        ensure!(
            !e.is_anti_item
                && e.windows_attributes & 0x400 == 0
                && matches!((e.windows_attributes >> 16) & 0xf000, 0 | 0x4000 | 0x8000),
            "Unsafe 7z entry"
        );
        Sink::receive(s, e.name.clone(), Some(e.size), e.is_directory, r)
    };
    ensure!(
        reader.archive().files.len() <= 100000,
        "Too many 7z entries"
    );
    if list {
        for e in &reader.archive().files {
            receive(e, &mut io::empty(), sink)?;
        }
    } else {
        let mut output_error = None;
        let result = reader.for_each_entries(|e, r| {
            // Errors from paths, cancellation or the output filesystem must
            // not be reported as password errors by the decoder.
            match receive(e, r, sink) {
                Ok(()) => Ok(true),
                Err(err) => {
                    output_error = Some(err);
                    Ok(false)
                }
            }
        });
        if let Some(err) = output_error {
            // The reader can report a decode error through the Sink's Read call.
            for cause in err.chain() {
                if let Some(io_error) = cause.downcast_ref::<io::Error>() {
                    if io_error
                        .get_ref()
                        .and_then(|e| e.downcast_ref::<sevenz_rust2::Error>())
                        .is_some_and(|e| matches!(e, sevenz_rust2::Error::PasswordRequired))
                    {
                        return Err(PasswordError::Required.into());
                    }
                    // 7z's encrypted payload checksum can fail on the last
                    // read. Only treat decoder InvalidData as a possible wrong password.
                    if password.is_some() && io_error.kind() == io::ErrorKind::InvalidData {
                        return Err(PasswordError::Incorrect.into());
                    }
                }
            }
            return Err(err);
        }
        result.map_err(seven_error)?;
    }
    Ok(())
}

fn seven_error(error: sevenz_rust2::Error) -> anyhow::Error {
    match error {
        sevenz_rust2::Error::PasswordRequired => PasswordError::Required.into(),
        sevenz_rust2::Error::MaybeBadPassword(_) => PasswordError::Incorrect.into(),
        error => error.into(),
    }
}

pub fn tar_read(mut r: impl Read, sink: &mut impl Sink) -> Result<()> {
    let mut ar = tar::Archive::new(&mut r);
    let mut next = None;
    // Raw iteration keeps GNU/PAX extension allocation under our control.
    for entry in ar.entries()?.raw(true) {
        let mut e = entry?;
        let kind = e.header().entry_type();
        if kind.is_gnu_longname() || kind.is_pax_local_extensions() {
            ensure!(
                next.is_none() && e.size() <= 65536,
                "Excessive TAR metadata"
            );
            if kind.is_gnu_longname() {
                let mut name = String::new();
                e.read_to_string(&mut name)?;
                next = Some(name.trim_end_matches('\0').to_owned());
            } else if let Some(items) = e.pax_extensions()? {
                for item in items {
                    let field = item?;
                    match field.key()? {
                        "path" => next = Some(field.value()?.to_owned()),
                        "size" | "linkpath" => anyhow::bail!("Unsupported TAR extension"),
                        _ => {}
                    }
                }
            }
            continue;
        }
        ensure!(
            kind.is_file() || kind.is_dir(),
            "TAR links and special entries are disabled"
        );
        let name = match next.take() {
            Some(s) => s,
            None => {
                String::from_utf8(e.path_bytes().into_owned()).context("Invalid TAR filename")?
            }
        };
        let name = name.strip_prefix("./").unwrap_or(&name);
        if kind.is_dir() && (name == "." || name.is_empty()) {
            continue;
        }
        sink.receive(name.into(), Some(e.size()), kind.is_dir(), &mut e)?;
    }
    ensure!(next.is_none(), "Dangling TAR extension");
    // Consume the trailer to verify frame checksums, bounding any padding.
    let mut trailer = [0u8; 8192];
    let mut n = 0;
    loop {
        let read = r.read(&mut trailer)?;
        if read == 0 {
            break;
        }
        n += read;
        ensure!(
            n <= 1 << 20 && trailer[..read].iter().all(|&x| x == 0),
            "Invalid TAR trailer"
        );
    }
    ensure!(n >= 512, "Missing TAR end marker");
    Ok(())
}
