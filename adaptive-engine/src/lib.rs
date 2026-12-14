use anyhow::{Result, bail, ensure};
use resource_manager::Budget;
use std::{
    fs::File,
    io::{Read, Seek},
    path::Path,
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Format {
    Zip,
    Seven,
    Rar,
    Tar,
    TarZst,
    Gzip,
    Xz,
    Lz4,
}
impl Format {
    pub fn parse(p: &Path) -> Result<Self> {
        let n = p.to_string_lossy().to_ascii_lowercase();
        for (ext, f) in [
            (".zip", Self::Zip),
            (".zip.001", Self::Zip),
            (".7z", Self::Seven),
            (".rar", Self::Rar),
            (".tar", Self::Tar),
            (".tar.zst", Self::TarZst),
            (".gz", Self::Gzip),
            (".xz", Self::Xz),
            (".lz4", Self::Lz4),
        ] {
            if n.ends_with(ext) {
                return Ok(f);
            }
        }
        bail!("Choose .zip, .7z, .rar, .tar, .tar.zst, .gz, .xz or .lz4")
    }
    pub fn method(self) -> &'static str {
        match self {
            Self::Zip | Self::Gzip => "deflate",
            Self::Seven => "lzma2",
            Self::Rar => "rar",
            Self::Tar => "store",
            Self::TarZst => "zstd",
            Self::Xz => "xz",
            Self::Lz4 => "lz4",
        }
    }
}
#[derive(Clone, Copy)]
pub struct Plan {
    pub format: Format,
    pub level: u32,
    pub workers: usize,
    pub dictionary: u32,
    pub sample: bool,
    pub budget: Budget,
}
impl Plan {
    pub fn choose(
        format: Format,
        mode: &str,
        level: Option<u32>,
        method: &str,
        budget: Budget,
        total: u64,
    ) -> Result<Self> {
        use Format::*;
        ensure!(
            method == "auto" || method == format.method() || (format == Zip && method == "store"),
            "Unsupported codec for {format:?}"
        );
        let z = format == TarZst;
        let default = match mode {
            "eco" => 2,
            "turbo" => 1,
            "balanced" | "custom" => {
                if z {
                    3
                } else {
                    6
                }
            }
            "smart" => {
                if z {
                    if total > 128 << 20 { 2 } else { 4 }
                } else if total > 256 << 20 {
                    3
                } else {
                    5
                }
            }
            "maximum" => {
                if z {
                    16
                } else {
                    9
                }
            }
            _ => bail!("Unknown mode"),
        };
        let fixed = matches!(format, Tar | Lz4) || method == "store";
        let mut n = level.unwrap_or(if fixed { 0 } else { default });
        ensure!(!fixed || n == 0, "This codec has no level");
        ensure!(
            if z { (1..=19).contains(&n) } else { n <= 9 },
            "Unsupported compression level"
        );
        ensure!(
            method != "deflate" || format != Zip || n > 0,
            "ZIP DEFLATE requires level 1–9"
        );
        let dictionary = budget.dictionary(total, n);
        let workers = match format {
            TarZst => {
                let cost = |l| match l {
                    0..=4 => 24,
                    5..=9 => 48,
                    10..=14 => 96,
                    15..=17 => 192,
                    _ => 320,
                };
                while level.is_none() && budget.fit(cost(n)).is_err() {
                    n -= 1;
                }
                budget
                    .fit(cost(n))?
                    .min(total.div_ceil(4 << 20).max(1) as usize)
            }
            Seven if total >= 16 << 20 => {
                let cost = 14 * (dictionary as u64 >> 20)
                    + 2 * (1u64 << [0, 0, 1, 2, 2, 3, 3, 4, 5, 6][n as usize])
                    + 16;
                budget
                    .fit(cost)
                    .unwrap_or(1)
                    .min(total.div_ceil(8 << 20) as usize)
            }
            Rar => 1,
            Zip => budget.fit(8)?,
            _ => 1,
        };
        Ok(Self {
            format,
            level: n,
            workers,
            dictionary,
            sample: mode == "smart" && level.is_none() && method == "auto",
            budget,
        })
    }
    pub fn zip_level(&self, path: &Path, size: u64, r: &mut File) -> Result<u32> {
        if !self.sample {
            return Ok(self.level);
        }
        if size < 48 {
            return Ok(0);
        }
        let mut data = [0; 8192];
        let n = r.read(&mut data)?;
        r.rewind()?;
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let compressed = matches!(
            ext.as_str(),
            "jpeg"
                | "jpg"
                | "webp"
                | "mp4"
                | "mp3"
                | "7z"
                | "zip"
                | "png"
                | "gz"
                | "zst"
                | "mkv"
                | "avif"
        );
        Ok(if skip(&data[..n], compressed) {
            0
        } else {
            self.level
        })
    }
}
fn skip(b: &[u8], compressed_ext: bool) -> bool {
    let magic = [
        &b"\x89PNG\r\n\x1a\n"[..],
        b"\xff\xd8\xff",
        b"PK\x03\x04",
        b"7z\xbc\xaf\x27\x1c",
        b"\x1f\x8b\x08",
        b"\x28\xb5\x2f\xfd",
    ]
    .iter()
    .any(|m| b.starts_with(m))
        || b.get(4..8) == Some(b"ftyp");
    if magic && compressed_ext {
        return true;
    }
    if b.len() < 1024 {
        return false;
    }
    let mut counts = [0u32; 256];
    for x in b {
        counts[*x as usize] += 1;
    }
    let h: f64 = counts
        .iter()
        .filter(|&&v| v > 0)
        .map(|&n| {
            let p = n as f64 / b.len() as f64;
            -p * p.log2()
        })
        .sum();
    h > if magic || compressed_ext { 7.6 } else { 7.94 }
}
#[test]
fn sample() {
    assert!(skip(b"\xff\xd8\xff", true));
    assert!(!skip(&[0; 8192], true));
}
#[test]
fn compatibility() {
    let b = Budget {
        mb: 128,
        workers: 2,
    };
    assert!(Plan::choose(Format::Zip, "smart", None, "lzma2", b, 0).is_err());
    assert!(Plan::choose(Format::TarZst, "maximum", Some(19), "zstd", b, 0).is_err());
}
