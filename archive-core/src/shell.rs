use super::*;

/// Inspect the central directory without attempting to unlock file contents.
pub fn encrypted(archive: &Path) -> Result<bool> {
    let base = volumes::base(archive)?;
    if Format::parse(base.as_deref().unwrap_or(archive))? != Format::Zip {
        return Ok(false);
    }
    fn inspect(reader: impl Read + io::Seek) -> Result<bool> {
        let left = std::cell::Cell::new(0);
        let zip = zip_read::open(reader, &left, Budget::new(256, 1, false)?)?;
        for i in 0..zip.len() {
            if zip.by_index_data(i)?.encrypted() {
                return Ok(true);
            }
        }
        Ok(false)
    }
    if base.is_some() {
        inspect(volumes::VolumeReader::from_first(archive)?)
    } else {
        inspect(open_archive(archive)?)
    }
}

/// Extract beside the archive. Finish validation and decompression before
/// publishing. An existing top-level item is always a conflict, even a folder.
pub fn extract_here(
    archive: &Path,
    opt: &Options,
    cancel: &AtomicBool,
    notify: impl FnMut(&Progress),
) -> Result<Report> {
    let archive = std::path::absolute(archive)?;
    let parent = archive.parent().context("Missing parent")?;
    guard::ancestors(parent)?;
    let stage = tempfile::tempdir_in(parent)?;
    let output = stage.path().join("payload");
    let report = run(
        Action::Extract,
        std::slice::from_ref(&archive),
        Some(&output),
        opt,
        cancel,
        notify,
    )?;
    let mut moves = Vec::new();
    for e in fs::read_dir(&output)? {
        let e = e?;
        let new = parent.join(e.file_name());
        guard::parent(&new)?;
        moves.push((e.path(), new));
    }
    ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
    for (index, (from, to)) in moves.iter().enumerate() {
        if let Err(err) = publish(from, to) {
            for (src, dst) in moves[..index].iter().rev() {
                let _ = publish(dst, src);
            }
            return Err(err)
                .context("Could not publish outputs. Check the destination for conflicts.");
        }
    }
    Ok(report)
}

#[cfg(windows)]
pub(super) fn publish(from: &Path, to: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileW(from: *const u16, to: *const u16) -> i32;
    }
    let wide = |path: &Path| -> Result<Vec<u16>> {
        let raw: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        if raw.len() < 248 {
            return Ok(raw);
        }
        // Rust's filesystem APIs handle long Windows paths, but CLI callers
        // may not have opted the executable into long paths for MoveFileW.
        // Use the parent directory's verbatim name without resolving the leaf.
        let absolute = std::path::absolute(path)?;
        let dir = absolute
            .parent()
            .context("Missing publish parent")?
            .canonicalize()?;
        let leaf = absolute.file_name().context("Missing publish filename")?;
        Ok(dir
            .join(leaf)
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect())
    };
    let (src, dst) = (wide(from)?, wide(to)?);
    // SAFETY: both owned UTF-16 buffers are NUL terminated and live through
    // the call. MoveFileW (no replacement flag) fails if the target exists.
    // File indexers and scanners may briefly hold files just after close.
    // Retry only the same non-replacing move. Never delete a competing target.
    for attempt in 0..=6 {
        if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } != 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if attempt == 6 || !matches!(err.raw_os_error(), Some(5 | 32 | 33)) || to.try_exists()? {
            return Err(err).context("Could not finish moving extracted files");
        }
        std::thread::sleep(std::time::Duration::from_millis(8 << attempt));
    }
    unreachable!()
}
#[cfg(not(windows))]
pub(super) fn publish(from: &Path, to: &Path) -> Result<()> {
    guard::parent(to)?;
    fs::rename(from, to)?;
    Ok(())
}
