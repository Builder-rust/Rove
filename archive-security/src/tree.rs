use crate::check;
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

// An extraction never needs more directory handles than the maximum path depth.
// Keep only the current directory chain open. On Windows deny delete/write
// sharing to prevent a component being replaced while output files are created.
pub struct OutputTree {
    base: PathBuf,
    current: PathBuf,
    handles: Vec<File>,
}

fn open_dir(path: &Path) -> Result<File> {
    #[cfg(windows)]
    let dir = {
        use std::os::windows::fs::OpenOptionsExt;
        const READ_ATTRIBUTES: u32 = 0x80;
        const SHARE_READ: u32 = 1;
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        File::options()
            .access_mode(READ_ATTRIBUTES)
            .share_mode(SHARE_READ)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(path)?
    };
    #[cfg(not(windows))]
    let dir = File::open(path)?;
    let m = dir.metadata()?;
    ensure!(m.is_dir(), "Not a directory");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(m.file_attributes() & 0x400 == 0, "Reparse point rejected");
    }
    Ok(dir)
}

impl OutputTree {
    pub fn new(base: &Path) -> Result<Self> {
        check(base)?;
        let handle = open_dir(base)?;
        Ok(Self {
            base: base.to_owned(),
            current: PathBuf::new(),
            handles: vec![handle],
        })
    }

    fn enter(&mut self, dir: &Path) -> Result<()> {
        #[cfg(not(windows))]
        {
            // The directory handles on Unix cannot prevent renames.
            self.current.clear();
            self.handles.truncate(1);
        }
        while !dir.starts_with(&self.current) {
            ensure!(self.current.pop(), "Invalid output path");
            self.handles.pop();
        }
        let rest = dir.strip_prefix(&self.current)?;
        let mut path = self.base.join(&self.current);
        for component in rest.components() {
            let Component::Normal(part) = component else {
                anyhow::bail!("Unsafe directory")
            };
            path.push(part);
            match fs::create_dir(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    check(&path)?;
                }
                Err(e) => return Err(e.into()),
            }
            self.handles.push(open_dir(&path)?);
            self.current.push(part);
        }
        Ok(())
    }

    /// Only accepts checked, relative archive paths. Enforce that here too,
    /// so callers cannot use this type as an arbitrary filesystem writer.
    pub fn create(&mut self, relative: &Path, dir: bool) -> Result<Option<File>> {
        ensure!(
            relative
                .components()
                .all(|x| matches!(x, Component::Normal(_))),
            "Invalid output path"
        );
        if dir {
            self.enter(relative)?;
            return Ok(None);
        }
        self.enter(relative.parent().context("Missing parent")?)?;
        let dest = self.base.join(relative);
        Ok(Some(File::create_new(&dest).with_context(|| {
            format!("Creating {}", relative.display())
        })?))
    }
}
