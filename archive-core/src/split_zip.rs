//! PKWARE split ZIPs use disk-relative offsets. Compression/AES stay in
//! the ZIP crate; this adapter only redistributes and translates records.
use super::*;
use std::{
    collections::BTreeMap,
    io::{Cursor, Seek, SeekFrom},
    num::NonZeroU64,
};

const LOCAL: &[u8; 4] = b"PK\x03\x04";
const CENTRAL: &[u8; 4] = b"PK\x01\x02";
const END: &[u8; 4] = b"PK\x05\x06";
const END64: &[u8; 4] = b"PK\x06\x06";
const LOCATOR: &[u8; 4] = b"PK\x06\x07";
const DISK_MARKER: &[u8; 4] = b"PK\x07\x08";
const MAX16: u64 = u16::MAX as u64;
const MAX32: u64 = u32::MAX as u64;
const MAX_DIRECTORY: u64 = 64 << 20;

fn word(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(b[i..i + 2].try_into().unwrap())
}
fn dword(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn qword(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}
fn put16(b: &mut [u8], i: usize, value: u16) {
    b[i..i + 2].copy_from_slice(&value.to_le_bytes());
}
fn put32(b: &mut [u8], i: usize, value: u32) {
    b[i..i + 4].copy_from_slice(&value.to_le_bytes());
}
fn put64(b: &mut [u8], i: usize, value: u64) {
    b[i..i + 8].copy_from_slice(&value.to_le_bytes());
}

#[derive(Clone, Copy, Default)]
struct Location {
    disk: u32,
    offset: u64,
}

struct End {
    central: Location,
    size: u64,
    entries: u64,
    entries_here: u64,
    disks: u32,
    comment: Vec<u8>,
}

impl End {
    fn read(last: &mut (impl Read + Seek)) -> Result<Self> {
        let len = last.seek(SeekFrom::End(0))?;
        let start = len.saturating_sub(65_535 + 22 + 20);
        last.seek(SeekFrom::Start(start))?;
        let mut tail = vec![0; (len - start) as usize];
        last.read_exact(&mut tail)?;
        let i = (0..tail.len().saturating_sub(21))
            .rev()
            .find(|&i| {
                tail[i..].starts_with(END)
                    && tail.len() - i - 22 == usize::from(word(&tail, i + 20))
            })
            .context("Missing ZIP end record or final volume")?;
        let r = &tail[i..];
        let mut end = Self {
            central: Location {
                disk: u32::from(word(r, 6)),
                offset: u64::from(dword(r, 16)),
            },
            size: u64::from(dword(r, 12)),
            entries: u64::from(word(r, 10)),
            entries_here: u64::from(word(r, 8)),
            disks: u32::from(word(r, 4)) + 1,
            comment: r[22..].to_vec(),
        };
        if i >= 20 && tail[i - 20..].starts_with(LOCATOR) {
            let locator = &tail[i - 20..i];
            end.disks = dword(locator, 16);
            ensure!(
                dword(locator, 4).checked_add(1) == Some(end.disks),
                "ZIP64 end record must be on the final disk"
            );
            let zip64_at = qword(locator, 8);
            ensure!(
                zip64_at
                    .checked_add(56)
                    .is_some_and(|n| n <= start + i as u64 - 20),
                "Invalid ZIP64 end offset"
            );
            last.seek(SeekFrom::Start(zip64_at))?;
            let mut r64 = [0; 56];
            last.read_exact(&mut r64)?;
            ensure!(
                r64.starts_with(END64)
                    && qword(&r64, 4)
                        .checked_add(zip64_at)
                        .and_then(|n| n.checked_add(12))
                        == Some(start + i as u64 - 20)
                    && dword(&r64, 16).checked_add(1) == Some(end.disks),
                "Invalid ZIP64 end record"
            );
            end.central = Location {
                disk: dword(&r64, 20),
                offset: qword(&r64, 48),
            };
            end.entries_here = qword(&r64, 24);
            end.entries = qword(&r64, 32);
            end.size = qword(&r64, 40);
        }
        ensure!(
            end.disks != 0
                && end.disks as usize <= volumes::MAX_PARTS
                && end.central.disk < end.disks,
            "Invalid ZIP disk count"
        );
        ensure!(
            end.size <= MAX_DIRECTORY && end.entries <= 100_000 && end.entries_here <= end.entries,
            "ZIP directory exceeds limits"
        );
        Ok(end)
    }

    fn uses_zip64(&self) -> bool {
        self.size >= MAX32 || self.central.offset >= MAX32 || self.entries >= MAX16
    }

    fn records(&self, final_offset: u64) -> Vec<u8> {
        let disk = self.disks - 1;
        let mut bytes = Vec::new();
        if self.uses_zip64() {
            let mut r = [0; 76];
            r[..4].copy_from_slice(END64);
            put64(&mut r, 4, 44);
            put16(&mut r, 12, 45);
            put16(&mut r, 14, 45);
            put32(&mut r, 16, disk);
            put32(&mut r, 20, self.central.disk);
            put64(&mut r, 24, self.entries_here);
            put64(&mut r, 32, self.entries);
            put64(&mut r, 40, self.size);
            put64(&mut r, 48, self.central.offset);
            r[56..60].copy_from_slice(LOCATOR);
            put32(&mut r, 60, disk);
            put64(&mut r, 64, final_offset);
            put32(&mut r, 72, self.disks);
            bytes.extend_from_slice(&r);
        }
        let mut r = [0; 22];
        r[..4].copy_from_slice(END);
        put16(&mut r, 4, disk as u16);
        put16(&mut r, 6, self.central.disk as u16);
        put16(&mut r, 8, self.entries_here.min(MAX16) as u16);
        put16(&mut r, 10, self.entries.min(MAX16) as u16);
        put32(&mut r, 12, self.size.min(MAX32) as u32);
        put32(&mut r, 16, self.central.offset.min(MAX32) as u32);
        put16(&mut r, 20, self.comment.len() as u16);
        bytes.extend_from_slice(&r);
        bytes.extend_from_slice(&self.comment);
        bytes
    }
}

struct Record {
    header: [u8; 46],
    name: Vec<u8>,
    extra: Vec<u8>,
    comment: Vec<u8>,
}

impl Record {
    fn read(r: &mut impl Read) -> Result<Self> {
        let mut header = [0; 46];
        r.read_exact(&mut header)?;
        ensure!(
            header.starts_with(CENTRAL),
            "Invalid ZIP central directory record"
        );
        let mut data = |index| -> Result<Vec<u8>> {
            let mut bytes = vec![0; word(&header, index).into()];
            r.read_exact(&mut bytes)?;
            Ok(bytes)
        };
        Ok(Self {
            name: data(28)?,
            extra: data(30)?,
            comment: data(32)?,
            header,
        })
    }

    fn translate(&mut self, map: impl FnOnce(Location) -> Result<Location>) -> Result<()> {
        let h = &mut self.header;
        let mut offset = u64::from(dword(h, 42));
        let mut disk = u32::from(word(h, 34));
        let size_fields =
            usize::from(dword(h, 24) == u32::MAX) + usize::from(dword(h, 20) == u32::MAX);
        let mut fields = Vec::new();
        let mut extra = self.extra.as_slice();
        let mut zip64 = None;
        while !extra.is_empty() {
            ensure!(extra.len() >= 4, "Malformed ZIP extra field");
            let end = 4 + usize::from(word(extra, 2));
            let field = extra.get(..end).context("Truncated ZIP extra field")?;
            if word(extra, 0) == 1 {
                ensure!(
                    zip64.replace(&field[4..]).is_none(),
                    "Duplicate ZIP64 extra field"
                );
            } else {
                fields.extend_from_slice(field);
            }
            extra = &extra[end..];
        }
        let values = zip64.unwrap_or_default();
        let sizes = values
            .get(..size_fields * 8)
            .context("Missing ZIP64 sizes")?;
        let mut index = sizes.len();
        if offset == MAX32 {
            ensure!(values.len() >= index + 8, "Missing ZIP64 member offset");
            offset = qword(values, index);
            index += 8;
        }
        if disk == u32::from(u16::MAX) {
            ensure!(values.len() >= index + 4, "Missing ZIP64 member disk");
            disk = dword(values, index);
        }
        let new = map(Location { disk, offset })?;
        ensure!(new.disk < u32::from(u16::MAX), "Too many ZIP disks");
        put16(h, 34, new.disk as u16);
        put32(h, 42, new.offset.min(MAX32) as u32);
        if !sizes.is_empty() || new.offset >= MAX32 {
            fields.extend_from_slice(&1u16.to_le_bytes());
            fields.extend_from_slice(
                &((sizes.len() + if new.offset >= MAX32 { 8 } else { 0 }) as u16).to_le_bytes(),
            );
            fields.extend_from_slice(sizes);
            if new.offset >= MAX32 {
                fields.extend_from_slice(&new.offset.to_le_bytes());
                let version = word(h, 6).max(45);
                put16(h, 6, version);
            }
        }
        put16(
            h,
            30,
            u16::try_from(fields.len()).context("ZIP extra fields too long")?,
        );
        self.extra = fields;
        Ok(())
    }

    fn len(&self) -> u64 {
        (46 + self.name.len() + self.extra.len() + self.comment.len()) as u64
    }

    fn write(&self, w: &mut impl Write) -> io::Result<()> {
        w.write_all(&self.header)?;
        w.write_all(&self.name)?;
        w.write_all(&self.extra)?;
        w.write_all(&self.comment)
    }
}

fn part(base: &Path, disk: u32) -> PathBuf {
    base.with_extension(format!("z{:02}", disk + 1))
}

fn siblings(base: &Path) -> Result<BTreeMap<u32, PathBuf>> {
    let stem = base
        .file_stem()
        .and_then(|n| n.to_str())
        .context("Invalid ZIP name")?;
    let mut parts = BTreeMap::new();
    let parent = base
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    for item in fs::read_dir(parent)? {
        let path = item?.path();
        let same = path.file_stem().and_then(|x| x.to_str()).is_some_and(|s| {
            if cfg!(windows) {
                s.eq_ignore_ascii_case(stem)
            } else {
                s == stem
            }
        });
        if same && let Some(ext) = path.extension().and_then(|s| s.to_str()) {
            let lower = ext.to_ascii_lowercase();
            if let Some(digits) = lower.strip_prefix('z')
                && let Ok(number) = digits.parse::<u32>()
                && digits == format!("{number:02}")
                && number > 0
            {
                ensure!(
                    (number as usize) < volumes::MAX_PARTS,
                    "Too many ZIP volumes"
                );
                ensure!(parts.insert(number, path).is_none(), "Duplicate ZIP volume");
            }
        }
    }
    Ok(parts)
}

pub(super) fn entry_point(path: &Path) -> Result<Option<PathBuf>> {
    let Some(ext) = path.extension().and_then(|n| n.to_str()) else {
        return Ok(None);
    };
    let lower = ext.to_ascii_lowercase();
    if let Some(num) = lower.strip_prefix('z')
        && num.len() >= 2
        && num.bytes().all(|b| b.is_ascii_digit())
    {
        let zip = path.with_extension("zip");
        ensure!(
            zip.try_exists()?,
            "Missing final ZIP volume: {}",
            zip.display()
        );
        return Ok(Some(zip));
    }
    Ok(None)
}

struct Parts<'a> {
    stage: &'a Path,
    paths: Vec<PathBuf>,
    current: BufWriter<File>,
    size: u64,
    here: Location,
    total: u64,
}

impl<'a> Parts<'a> {
    fn new(stage: &'a Path, size: u64) -> Result<Self> {
        let path = stage.join("0");
        let current = BufWriter::new(File::create_new(&path)?);
        Ok(Self {
            stage,
            paths: vec![path],
            current,
            size,
            here: Location::default(),
            total: 0,
        })
    }

    fn reserve(&mut self, len: u64) -> Result<()> {
        ensure!(
            len <= self.size,
            "A ZIP header or the final directory trailer requires {len} bytes in one volume"
        );
        if len > self.size - self.here.offset {
            self.current.flush()?;
            ensure!(
                self.paths.len() < volumes::MAX_PARTS,
                "Too many ZIP volumes"
            );
            self.here.disk += 1;
            self.here.offset = 0;
            let path = self.stage.join(self.here.disk.to_string());
            self.current = BufWriter::new(File::create_new(&path)?);
            self.paths.push(path);
        }
        Ok(())
    }
}

impl Write for Parts<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        self.reserve(1).map_err(io::Error::other)?;
        let n = (self.size - self.here.offset).min(buf.len() as u64) as usize;
        let n = self.current.write(&buf[..n])?;
        self.here.offset += n as u64;
        self.total = self
            .total
            .checked_add(n as u64)
            .ok_or_else(|| io::Error::other("ZIP size overflow"))?;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.current.flush()
    }
}

fn transfer(
    job: &mut Job,
    input: &mut impl Read,
    output: &mut impl Write,
    mut left: u64,
) -> Result<()> {
    while left > 0 {
        job.tick()?;
        let n = left.min(job.buf.len() as u64) as usize;
        input.read_exact(&mut job.buf[..n])?;
        output.write_all(&job.buf[..n])?;
        left -= n as u64;
    }
    Ok(())
}

pub(super) fn create(
    job: &mut Job,
    plan: Plan,
    files: &[Source],
    base: &Path,
    bytes: NonZeroU64,
    verify: bool,
) -> Result<()> {
    let base = output_in_verified_parent(base)?;
    let _lock = volumes::reserve(&base)?;
    ensure!(
        !base.try_exists()? && siblings(&base)?.is_empty(),
        "A ZIP volume with this name already exists"
    );
    let stage = tempfile::tempdir_in(guard::parent(&base)?)?;
    let mut input = tempfile::tempfile_in(stage.path())?;
    zip_write(plan, job, files, &mut input)?;
    ensure!(job.p.done == job.p.total, "Input changed while compressing");
    let mut end = End::read(&mut input)?;
    // A small archive can remain an ordinary single .zip.
    if input.metadata()?.len() <= bytes.get() {
        let mut single = tempfile::NamedTempFile::new_in(stage.path())?;
        let size = input.metadata()?.len();
        input.rewind()?;
        transfer(job, &mut input, single.as_file_mut(), size)?;
        job.p.archive_bytes = size;
        if verify {
            verify_archive(job, |test| {
                zip_read::read(test, single.reopen()?, plan.budget)
            })?;
        }
        job.tick()?;
        single.persist_noclobber(base)?;
        return Ok(());
    }
    let original_central = end.central.offset;
    let mut index = BufReader::new(input.try_clone()?);
    // File::try_clone shares the cursor, so read central records into bounded
    // memory before seeking through the local records.
    index.seek(SeekFrom::Start(original_central))?;
    let mut directory = (&mut index).take(end.size);
    let mut records = Vec::with_capacity(end.entries as usize);
    let mut locals = BTreeMap::new();
    for _ in 0..end.entries {
        job.tick()?;
        let mut record = Record::read(&mut directory)?;
        record.translate(|loc| {
            ensure!(
                loc.disk == 0 && loc.offset < original_central,
                "Invalid original ZIP offset"
            );
            ensure!(
                locals.insert(loc.offset, Location::default()).is_none(),
                "Duplicate ZIP local record"
            );
            Ok(loc)
        })?;
        records.push(record);
    }
    ensure!(
        directory.limit() == 0,
        "Invalid ZIP central directory length"
    );
    drop(index);
    input.rewind()?;
    let mut input = BufReader::new(input);
    let mut parts = Parts::new(stage.path(), bytes.get())?;
    parts.write_all(DISK_MARKER)?;
    let mut cursor = 0;
    for (&offset, location) in &mut locals {
        let gap = offset
            .checked_sub(cursor)
            .context("Overlapping ZIP headers")?;
        transfer(job, &mut input, &mut parts, gap)?;
        let mut local = [0; 30];
        input.read_exact(&mut local)?;
        ensure!(local.starts_with(LOCAL), "Invalid local ZIP header");
        let tail = u64::from(word(&local, 26)) + u64::from(word(&local, 28));
        parts.reserve(30 + tail)?;
        *location = parts.here;
        parts.write_all(&local)?;
        transfer(job, &mut input, &mut parts, tail)?;
        cursor = offset + 30 + tail;
    }
    transfer(
        job,
        &mut input,
        &mut parts,
        original_central
            .checked_sub(cursor)
            .context("Overlapping ZIP directory")?,
    )?;
    let central_start = parts.total;
    let mut per_disk = BTreeMap::<u32, u64>::new();
    end.central = parts.here;
    for (i, record) in records.iter_mut().enumerate() {
        job.tick()?;
        record.translate(|loc| {
            locals
                .get(&loc.offset)
                .copied()
                .context("Missing local ZIP record")
        })?;
        parts.reserve(record.len())?;
        if i == 0 {
            end.central = parts.here;
        }
        *per_disk.entry(parts.here.disk).or_default() += 1;
        record.write(&mut parts)?;
    }
    end.size = parts.total - central_start;
    let len = 22 + end.comment.len() as u64 + if end.uses_zip64() { 76 } else { 0 };
    parts.reserve(len)?;
    if end.entries == 0 {
        end.central = parts.here;
    }
    end.disks = parts.here.disk + 1;
    end.entries_here = per_disk.get(&parts.here.disk).copied().unwrap_or(0);
    parts.write_all(&end.records(parts.here.offset))?;
    parts.flush()?;
    job.p.archive_bytes = parts.total;
    let paths = parts.paths;
    drop(parts.current);
    let last = paths.last().context("Missing ZIP volume")?;
    if verify {
        verify_archive(job, |test| {
            let last = open_archive(last)?;
            let reader = normalized(last, paths.clone())?.context("Missing ZIP parts")?;
            zip_read::read_numbered(test, reader, plan.budget)
        })?;
    }
    // Open the final .zip to browse/extract. Publish that entry point last.
    let moves = paths
        .into_iter()
        .enumerate()
        .map(|(i, path)| {
            let dest = if i + 1 == end.disks as usize {
                base.clone()
            } else {
                part(&base, i as u32)
            };
            (path, dest)
        })
        .rev()
        .collect();
    volumes::publish(moves, job.cancel)
}

pub(super) fn probe(
    base: &Path,
    mut last: &File,
    explicit: bool,
    detected: &Result<Format>,
) -> Result<Option<Normalized>> {
    let zip = detected.as_ref().is_ok_and(|f| *f == Format::Zip);
    let plausible = explicit
        || zip
        || (detected.is_err() && Format::suffix(base, true).is_some_and(|(_, f)| f == Format::Zip));
    if !plausible {
        return Ok(None);
    }
    let result = End::read(&mut last);
    last.rewind()?;
    let end = match result {
        Ok(end) => end,
        // The main ZIP parser handles preambles and compatible trailers.
        Err(_) if zip && !explicit => return Ok(None),
        Err(error) => return Err(error),
    };
    if end.disks == 1 {
        ensure!(
            !explicit,
            "The selected part does not belong to a split ZIP"
        );
        return Ok(None);
    }
    let mut names = siblings(base)?;
    let mut files = Vec::new();
    for n in 1..end.disks {
        files.push(
            names
                .remove(&n)
                .with_context(|| format!("Missing ZIP volume: {}", part(base, n - 1).display()))?,
        );
    }
    ensure!(names.is_empty(), "Unexpected additional ZIP volumes");
    files.push(base.to_owned());
    normalized(last, files)
}

fn normalized(last: impl Read + Seek, paths: Vec<PathBuf>) -> Result<Option<Normalized>> {
    let mut last = last;
    let mut end = End::read(&mut last)?;
    if end.disks == 1 {
        return Ok(None);
    }
    ensure!(paths.len() == end.disks as usize, "Missing ZIP volumes");
    let mut source = volumes::VolumeReader::new(
        paths
            .into_iter()
            .enumerate()
            .map(|(i, p)| (i + 1, p))
            .collect(),
    )?;
    let central = source.disk_offset(end.central.disk as usize, end.central.offset)?;
    ensure!(
        central
            .checked_add(end.size)
            .is_some_and(|n| n <= source.len()),
        "Truncated ZIP central directory"
    );
    // The ZIP crate can now validate a conventional single-disk view. Only
    // central metadata is copied; payload reads still use the original parts.
    source.seek(SeekFrom::Start(central))?;
    let mut bytes = Vec::new();
    let physical_size = source.len();
    let mut cursor = BufReader::new(&mut source).take(end.size);
    for _ in 0..end.entries {
        let record = Record::read(&mut cursor)?;
        // A logical offset is computed after reading directory data below.
        record.write(&mut bytes)?;
    }
    ensure!(cursor.limit() == 0, "Invalid split ZIP directory length");
    let mut before = Cursor::new(bytes);
    let mut directory = Vec::new();
    for _ in 0..end.entries {
        let mut record = Record::read(&mut before)?;
        record.translate(|loc| {
            let offset = source.disk_offset(loc.disk as usize, loc.offset)?;
            ensure!(offset < central, "Invalid local ZIP record location");
            Ok(Location { disk: 0, offset })
        })?;
        record.write(&mut directory)?;
        ensure!(
            directory.len() as u64 <= MAX_DIRECTORY,
            "ZIP directory exceeds limits"
        );
    }
    end.central = Location {
        disk: 0,
        offset: central,
    };
    end.size = directory.len() as u64;
    end.disks = 1;
    end.entries_here = end.entries;
    directory.extend_from_slice(&end.records(central + end.size));
    source.rewind()?;
    Ok(Some(Normalized {
        source,
        directory: Cursor::new(directory),
        central,
        physical_size,
        pos: 0,
    }))
}

pub(super) struct Normalized {
    source: volumes::VolumeReader,
    directory: Cursor<Vec<u8>>,
    central: u64,
    pub physical_size: u64,
    pos: u64,
}

impl Read for Normalized {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let n = if self.pos < self.central {
            self.source.seek(SeekFrom::Start(self.pos))?;
            let max = (self.central - self.pos).min(buffer.len() as u64) as usize;
            self.source.read(&mut buffer[..max])?
        } else {
            self.directory.set_position(self.pos - self.central);
            self.directory.read(buffer)?
        };
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Normalized {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let end = self.central + self.directory.get_ref().len() as u64;
        self.pos = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => end.checked_add_signed(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
        }
        .ok_or_else(|| io::Error::other("Invalid ZIP offset"))?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zip64_offsets_cross_the_terabyte_boundary() -> Result<()> {
        let offset = 10_000_000_000_000;
        let mut record = Record {
            header: [0; 46],
            name: vec![],
            extra: vec![],
            comment: vec![],
        };
        record.translate(|_| Ok(Location { disk: 7, offset }))?;
        assert_eq!(dword(&record.header, 42), u32::MAX);
        record.translate(|location| {
            assert_eq!(location.disk, 7);
            assert_eq!(location.offset, offset);
            Ok(Location {
                disk: 0,
                offset: offset * 2,
            })
        })?;
        assert_eq!(qword(&record.extra, 4), offset * 2);
        let end = End {
            central: Location { disk: 7, offset },
            size: 100,
            entries: 1,
            entries_here: 0,
            disks: 8,
            comment: Vec::new(),
        };
        let records = end.records(offset + 100);
        assert_eq!(qword(&records, 48), offset);
        assert_eq!(qword(&records, 64), offset + 100);
        assert_eq!(dword(&records, 72), 8);
        Ok(())
    }
}
