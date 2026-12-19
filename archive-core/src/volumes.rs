//! Numbered 7z and ZIP parts are consecutive byte ranges of one archive.

use super::{guard, open_archive, output_in_verified_parent};
use anyhow::{Context, Result, ensure};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    num::NonZeroU64,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::{TempDir, TempPath};

pub(super) const MAX_PARTS: usize = 10_000;

#[cfg(windows)]
pub(super) fn check_filesystem(output: &Path, bytes: NonZeroU64) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        fn GetVolumePathNameW(file: *const u16, volume: *mut u16, len: u32) -> i32;
        fn GetVolumeInformationW(
            root: *const u16,
            name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            component_len: *mut u32,
            flags: *mut u32,
            fs_name: *mut u16,
            fs_len: u32,
        ) -> i32;
    }
    if bytes.get() <= u64::from(u32::MAX) {
        return Ok(());
    }
    let parent = guard::parent(output)?.canonicalize()?;
    let path: Vec<_> = parent.as_os_str().encode_wide().chain([0]).collect();
    let mut root = vec![0u16; 32_768];
    let mut filesystem = [0u16; 32];
    use std::ptr::null_mut;
    // Some remote filesystem providers do not report a volume type. In that
    // case the staged write still propagates filesystem errors before publish.
    let known = unsafe {
        GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) != 0
            && GetVolumeInformationW(
                root.as_ptr(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                filesystem.as_mut_ptr(),
                filesystem.len() as u32,
            ) != 0
    };
    if known {
        let end = filesystem
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(filesystem.len());
        ensure!(
            !matches!(
                String::from_utf16_lossy(&filesystem[..end]).as_str(),
                "FAT" | "FAT32"
            ),
            "The destination filesystem allows at most 4,294,967,295 bytes per volume"
        );
    }
    Ok(())
}

#[cfg(not(windows))]
pub(super) fn check_filesystem(_: &Path, _: NonZeroU64) -> Result<()> {
    Ok(())
}

fn part_number(name: &str) -> Option<(&str, usize)> {
    let (base, index) = name.rsplit_once('.')?;
    let extension = Path::new(base).extension()?.to_str()?;
    if !(extension.eq_ignore_ascii_case("7z") || extension.eq_ignore_ascii_case("zip"))
        || index.len() < 3
        || !index.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let number = index.parse::<usize>().ok()?;
    (number > 0 && index == format!("{number:03}")).then_some((base, number))
}

pub fn is_first_volume(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .and_then(part_number)
        .is_some_and(|(_, index)| index == 1)
}

pub fn base(path: &Path) -> Result<Option<PathBuf>> {
    let Some((base, number)) = path
        .file_name()
        .and_then(OsStr::to_str)
        .and_then(part_number)
    else {
        return Ok(None);
    };
    ensure!(number == 1, "Open the first archive volume ({base}.001)");
    Ok(Some(path.with_file_name(base)))
}

fn part(base: &Path, index: usize) -> PathBuf {
    let mut name = base.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{index:03}"));
    base.with_file_name(name)
}

fn parts(base: &Path) -> Result<Vec<(usize, PathBuf)>> {
    let name = base
        .file_name()
        .and_then(OsStr::to_str)
        .context("Invalid volume name")?;
    let parent = base
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut volumes = Vec::new();
    for item in fs::read_dir(parent)? {
        let item = item?;
        if let Some((prefix, number)) = item.file_name().to_str().and_then(part_number) {
            let same_name = if cfg!(windows) {
                prefix.eq_ignore_ascii_case(name)
            } else {
                prefix == name
            };
            if same_name {
                ensure!(
                    number <= MAX_PARTS && volumes.len() < MAX_PARTS,
                    "Too many archive volumes (limit {MAX_PARTS})"
                );
                volumes.push((number, item.path()));
            }
        }
    }
    volumes.sort_unstable_by_key(|(number, _)| *number);
    Ok(volumes)
}

fn seek_pos(pos: u64, len: u64, seek: SeekFrom) -> io::Result<u64> {
    match seek {
        SeekFrom::Start(position) => Some(position),
        SeekFrom::End(offset) => len.checked_add_signed(offset),
        SeekFrom::Current(offset) => pos.checked_add_signed(offset),
    }
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid volume offset"))
}

pub struct VolumeReader {
    parts: Vec<(u64, PathBuf)>,
    current: Option<(usize, File)>,
    pos: u64,
    len: u64,
}

impl VolumeReader {
    pub fn from_first(first: &Path) -> Result<Self> {
        guard::ancestors(first)?;
        ensure!(
            guard::check(first)?.is_file(),
            "Select the first archive volume file"
        );
        let actual = first.canonicalize()?;
        let base = base(&actual)?.context("Select the first archive volume file")?;
        Self::new(parts(&base)?)
    }

    pub(super) fn new(numbered: Vec<(usize, PathBuf)>) -> Result<Self> {
        ensure!(!numbered.is_empty(), "No archive volumes found");
        let mut parts = Vec::with_capacity(numbered.len());
        let mut len = 0u64;
        for (i, (number, path)) in numbered.into_iter().enumerate() {
            ensure!(
                number == i + 1,
                "Missing or duplicate archive volume {:03}",
                i + 1
            );
            let meta = guard::check(&path)?;
            ensure!(
                meta.is_file() && meta.len() > 0,
                "Invalid archive volume: {}",
                path.display()
            );
            len = len
                .checked_add(meta.len())
                .context("Archive volume size overflow")?;
            parts.push((len, path));
        }
        Ok(Self {
            parts,
            current: None,
            pos: 0,
            len,
        })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub(super) fn disk_offset(&self, disk: usize, offset: u64) -> Result<u64> {
        let end = self.parts.get(disk).context("Missing ZIP disk")?.0;
        let start = disk.checked_sub(1).map_or(0, |i| self.parts[i].0);
        ensure!(offset <= end - start, "Invalid ZIP disk-relative offset");
        Ok(start + offset)
    }
}

impl Read for VolumeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let index = self.parts.partition_point(|(end, _)| *end <= self.pos);
        let start = if index == 0 {
            0
        } else {
            self.parts[index - 1].0
        };
        let (end, path) = &self.parts[index];
        if self.current.as_ref().is_none_or(|(i, _)| *i != index) {
            let file = open_archive(path).map_err(io::Error::other)?;
            if file.metadata()?.len() != end - start {
                return Err(io::Error::other(
                    "Archive volume changed size while reading",
                ));
            }
            self.current = Some((index, file));
        }
        let file = &mut self.current.as_mut().unwrap().1;
        if file.stream_position()? != self.pos - start {
            file.seek(SeekFrom::Start(self.pos - start))?;
        }
        let max = (end - self.pos).min(buf.len() as u64) as usize;
        let count = file.read(&mut buf[..max])?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Truncated archive volume",
            ));
        }
        self.pos += count as u64;
        Ok(count)
    }
}

impl Seek for VolumeReader {
    fn seek(&mut self, seek: SeekFrom) -> io::Result<u64> {
        self.pos = seek_pos(self.pos, self.len, seek)?;
        Ok(self.pos)
    }
}

pub struct VolumeWriter {
    base: PathBuf,
    stage: TempDir,
    size: u64,
    current: Option<(usize, File)>,
    pos: u64,
    len: u64,
}

impl VolumeWriter {
    pub fn new(base: &Path, size: NonZeroU64) -> Result<Self> {
        let base = output_in_verified_parent(base)?;
        ensure!(!base.try_exists()?, "Archive already exists");
        let stage = tempfile::Builder::new()
            .prefix(".rove-volumes-")
            .tempdir_in(guard::parent(&base)?)?;
        Ok(Self {
            base,
            stage,
            size: size.get(),
            current: None,
            pos: 0,
            len: 0,
        })
    }

    fn staged_part(&self, index: usize) -> PathBuf {
        self.stage.path().join(index.to_string())
    }

    fn numbered_parts(&self) -> impl DoubleEndedIterator<Item = (usize, PathBuf)> + '_ {
        (1..=self.len.div_ceil(self.size) as usize).map(|i| (i, self.staged_part(i)))
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn reader(&self) -> Result<VolumeReader> {
        VolumeReader::new(self.numbered_parts().collect())
    }

    pub fn close_current(&mut self) -> io::Result<()> {
        self.flush()?;
        self.current.take();
        Ok(())
    }

    pub fn publish(mut self, cancel: &AtomicBool) -> Result<()> {
        self.close_current()?;
        let _lock = reserve(&self.base)?;
        ensure!(!self.base.try_exists()?, "Archive already exists");
        ensure!(
            parts(&self.base)?.is_empty(),
            "A volume with this archive name already exists"
        );
        let volumes = self
            .numbered_parts()
            .map(|(index, from)| (from, part(&self.base, index)))
            .collect();
        publish(volumes, cancel)
    }
}

pub(super) fn reserve(base: &Path) -> Result<TempPath> {
    guard::parent(base)?;
    let mut lock_name = base.as_os_str().to_os_string();
    lock_name.push(".rove-lock");
    let lock_name = PathBuf::from(lock_name);
    // Serialize publication by base name so two different part counts
    // cannot race. Only this instance owns the newly created lock path.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_name)
        .context("Could not reserve the volume output name")?;
    Ok(TempPath::try_from_path(lock_name)?)
}

/// Publish the entry-point volume last.
pub(super) fn publish(volumes: Vec<(PathBuf, PathBuf)>, cancel: &AtomicBool) -> Result<()> {
    let mut moved = Vec::<(PathBuf, PathBuf)>::new();
    for (from, to) in volumes.into_iter().rev() {
        let result = (|| {
            ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
            TempPath::try_from_path(&from)?.persist_noclobber(&to)?;
            Ok::<_, anyhow::Error>(())
        })();
        if let Err(error) = result {
            for (published, staged) in moved.iter().rev() {
                // Roll back only paths published by this operation. Moving
                // them back lets the staging directory own cleanup again.
                super::shell::publish(published, staged).with_context(|| {
                    format!(
                        "Could not remove an incomplete volume: {}",
                        published.display()
                    )
                })?;
            }
            return Err(error).context("Could not publish archive volumes");
        }
        moved.push((to, from));
    }
    Ok(())
}

impl Write for VolumeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.pos > self.len {
            // sevenz-rust2 reserves the 32-byte signature before writing the
            // payload; materialize that gap even if it spans several volumes.
            let gap = self.pos - self.len;
            if gap > 32 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Unexpected gap in 7z output",
                ));
            }
            self.pos = self.len;
            self.write_all(&[0; 32][..gap as usize])?;
        }
        let index = self.pos / self.size;
        if index >= MAX_PARTS as u64 {
            return Err(io::Error::other(
                "The archive needs more than 10,000 volumes. Increase the volume size.",
            ));
        }
        let index = index as usize + 1;
        if self.current.as_ref().is_none_or(|(open, _)| *open != index) {
            self.flush()?;
            let file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(self.staged_part(index))?;
            self.current = Some((index, file));
        }
        let next = self.pos % self.size;
        let count = (self.size - next).min(buf.len() as u64) as usize;
        let file = &mut self.current.as_mut().unwrap().1;
        if file.stream_position()? != next {
            file.seek(SeekFrom::Start(next))?;
        }
        let written = file.write(&buf[..count])?;
        self.pos = self
            .pos
            .checked_add(written as u64)
            .ok_or_else(|| io::Error::other("Archive size overflow"))?;
        self.len = self.len.max(self.pos);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some((_, file)) = &self.current {
            file.sync_all()?;
        }
        Ok(())
    }
}

impl Seek for VolumeWriter {
    fn seek(&mut self, seek: SeekFrom) -> io::Result<u64> {
        self.pos = seek_pos(self.pos, self.len, seek)?;
        Ok(self.pos)
    }
}
