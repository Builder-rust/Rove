use anyhow::{Context, Result, ensure};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

pub fn safe(name: &str) -> Result<PathBuf> {
    ensure!(name.len() <= 4096, "Path too long");
    let normalized = name.replace('\\', "/");
    let s = normalized.strip_suffix('/').unwrap_or(&normalized);
    ensure!(s.split('/').count() <= 64, "Path too deep");
    for part in s.split('/') {
        ensure!(
            !part.is_empty()
                && !part.ends_with([' ', '.'])
                && !part
                    .chars()
                    .any(|c| c.is_control() || r#":*?"<>|"#.contains(c)),
            "Unsafe path {name:?}"
        );
        let base = part
            .split('.')
            .next()
            .unwrap()
            .trim_end()
            .to_ascii_uppercase();
        ensure!(
            !matches!(
                base.as_str(),
                "CON" | "NUL" | "PRN" | "AUX" | "CLOCK$" | "CONIN$" | "CONOUT$"
            ) && !(["COM", "LPT"]
                .iter()
                .any(|x| base
                    .strip_prefix(x)
                    .is_some_and(|d| d.chars().count() == 1 && "0123456789¹²³".contains(d)))),
            "Device name {name:?}"
        );
    }
    Ok(s.into())
}

pub fn check(path: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(path).with_context(|| format!("Inspecting {}", path.display()))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            m.file_attributes() & 0x400 == 0,
            "Reparse point rejected: {}",
            path.display()
        );
    }
    ensure!(m.is_file() || m.is_dir(), "Link or special file rejected");
    Ok(m)
}
pub fn ancestors(path: &Path) -> Result<()> {
    for a in std::path::absolute(path)?.ancestors() {
        if a.try_exists()? {
            check(a)?;
        }
    }
    Ok(())
}
pub fn parent(path: &Path) -> Result<&Path> {
    ensure!(path.file_name().is_some(), "Choose a new output name");
    let p = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    ancestors(p)?;
    ensure!(check(p)?.is_dir(), "Output parent must be a directory");
    ensure!(
        !path.try_exists()? && fs::symlink_metadata(path).is_err(),
        "Output already exists: {}",
        path.display()
    );
    Ok(p)
}
#[derive(Default)]
pub struct Index {
    names: HashSet<String>,
    bytes: usize,
}
impl Index {
    pub fn insert(&mut self, name: &str) -> Result<PathBuf> {
        let path = safe(name)?;
        self.bytes += name.len();
        ensure!(
            self.names.len() < 100_000 && self.bytes <= 16 * 1024 * 1024,
            "Archive metadata limit reached"
        );
        ensure!(
            self.names.insert(path.to_string_lossy().to_lowercase()),
            "Duplicate path: {name:?}"
        );
        Ok(path)
    }
}
#[test]
fn hostile_names() {
    for name in [
        "",
        "..",
        "a/../../out",
        "/abs",
        r"C:\bad",
        r"\\host\dir",
        "a:b",
        "x/NUL.txt",
        "COM¹",
        "a. ",
        "a/./b",
        "a//b",
        r"a\..\x",
        "aux .txt",
    ] {
        assert!(safe(name).is_err(), "{name:?}");
    }
    assert!(safe("目录/hello.txt").is_ok());
}
mod tree;
pub use tree::OutputTree;
