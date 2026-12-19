use anyhow::{Context, Result, bail, ensure};
use resource_manager::Budget;
use std::num::NonZeroU64;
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
    TarGzip,
    TarBzip2,
    TarXz,
    TarZst,
    TarLz4,
    TarLzma,
    Gzip,
    Bzip2,
    Xz,
    Zstd,
    Lz4,
    Lzma,
    Ar,
    Cpio,
    Cab,
}

#[derive(Clone, Copy)]
pub struct Capability {
    pub format: Format,
    pub suffix: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub method: &'static str,
    pub codec: &'static str,
    pub max_level: usize,
    pub stream: bool,
}

macro_rules! capability {
    ($format:ident, $suffix:literal, $label:literal, $category:literal, $method:literal, $codec:literal, $max:literal) => {
        Capability {
            format: Format::$format,
            suffix: $suffix,
            label: $label,
            category: $category,
            method: $method,
            codec: $codec,
            max_level: $max,
            stream: matches!(
                Format::$format,
                Format::Gzip
                    | Format::Bzip2
                    | Format::Xz
                    | Format::Zstd
                    | Format::Lz4
                    | Format::Lzma
            ),
        }
    };
}

pub static WRITABLE: &[Capability] = &[
    capability!(Zip, "zip", "ZIP", "Popular", "deflate", "Deflate", 15),
    capability!(Rar, "rar", "RAR", "Popular", "rar", "RAR5", 5),
    capability!(Seven, "7z", "7-Zip", "Popular", "lzma2", "LZMA2", 9),
    capability!(Tar, "tar", "TAR", "Tape archives", "store", "Store", 0),
    capability!(
        TarGzip,
        "tar.gz",
        "TAR.GZ",
        "Tape archives",
        "deflate",
        "Deflate",
        9
    ),
    capability!(
        TarBzip2,
        "tar.bz2",
        "TAR.BZ2",
        "Tape archives",
        "bzip2",
        "BZIP2",
        9
    ),
    capability!(TarXz, "tar.xz", "TAR.XZ", "Tape archives", "xz", "LZMA2", 9),
    capability!(
        TarZst,
        "tar.zst",
        "TAR.ZST",
        "Tape archives",
        "zstd",
        "Zstandard",
        19
    ),
    capability!(
        TarLz4,
        "tar.lz4",
        "TAR.LZ4",
        "Tape archives",
        "lz4",
        "LZ4",
        0
    ),
    capability!(
        TarLzma,
        "tar.lzma",
        "TAR.LZMA",
        "Tape archives",
        "lzma",
        "LZMA",
        9
    ),
    capability!(
        Gzip,
        "gz",
        "GZIP",
        "Single-file compression",
        "deflate",
        "Deflate",
        9
    ),
    capability!(
        Bzip2,
        "bz2",
        "BZIP2",
        "Single-file compression",
        "bzip2",
        "BZIP2",
        9
    ),
    capability!(Xz, "xz", "XZ", "Single-file compression", "xz", "LZMA2", 9),
    capability!(
        Zstd,
        "zst",
        "Zstandard",
        "Single-file compression",
        "zstd",
        "Zstandard",
        19
    ),
    capability!(
        Lz4,
        "lz4",
        "LZ4",
        "Single-file compression",
        "lz4",
        "LZ4",
        0
    ),
    capability!(
        Lzma,
        "lzma",
        "LZMA",
        "Single-file compression",
        "lzma",
        "LZMA",
        9
    ),
    capability!(Ar, "ar", "AR", "Additional archives", "store", "Store", 0),
    capability!(
        Cpio,
        "cpio",
        "CPIO",
        "Additional archives",
        "store",
        "Store",
        0
    ),
];

pub const READ_ALIASES: &[(&str, Format)] = &[
    ("zip.001", Format::Zip),
    ("7z.001", Format::Seven),
    ("tgz", Format::TarGzip),
    ("tbz", Format::TarBzip2),
    ("tbz2", Format::TarBzip2),
    ("txz", Format::TarXz),
    ("tzst", Format::TarZst),
    ("jar", Format::Zip),
    ("apk", Format::Zip),
    ("zipx", Format::Zip),
    ("a", Format::Ar),
    ("deb", Format::Ar),
    ("cab", Format::Cab),
];

pub const SIZE_UNITS: &[(&str, u64)] = &[
    ("B", 1),
    ("KB", 1_000),
    ("MB", 1_000_000),
    ("GB", 1_000_000_000),
    ("TB", 1_000_000_000_000),
    ("KiB", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
    ("TiB", 1 << 40),
];

/// Work right to left in base ten. Any nonzero remainder represents a
/// fractional byte, even when the fraction has more digits than fit in u128.
pub fn parse_size(input: &str, separator: &str, unit: u64) -> Result<Option<NonZeroU64>> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    let (whole, fraction) = input
        .split_once(separator)
        .or_else(|| input.split_once('.'))
        .unwrap_or((input, ""));
    ensure!(
        !(whole.is_empty() && fraction.is_empty())
            && whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit()),
        "Enter a positive decimal number without thousands separators"
    );
    let whole = if whole.is_empty() {
        0
    } else {
        whole
            .parse::<u64>()
            .map_err(|_| anyhow::anyhow!("Size exceeds the 64-bit byte limit"))?
    };
    let mut carry = 0u128;
    for digit in fraction.bytes().rev() {
        let value = carry + u128::from(digit - b'0') * u128::from(unit);
        ensure!(
            value.is_multiple_of(10),
            "Size must equal a whole number of bytes"
        );
        carry = value / 10;
    }
    let bytes = whole
        .checked_mul(unit)
        .and_then(|n| n.checked_add(carry as u64))
        .ok_or_else(|| anyhow::anyhow!("Size exceeds the 64-bit byte limit"))?;
    Ok(Some(NonZeroU64::new(bytes).ok_or_else(|| {
        anyhow::anyhow!("Size must be greater than zero")
    })?))
}

impl Format {
    pub fn parse(p: &Path) -> Result<Self> {
        Self::suffix(p, false).map(|(_, f)| f).ok_or_else(|| {
            anyhow::anyhow!("Choose a writable output extension (see `rove formats`)")
        })
    }
    pub fn suffix(p: &Path, aliases: bool) -> Option<(&'static str, Self)> {
        let name = p.file_name()?.to_str()?.to_ascii_lowercase();
        READ_ALIASES
            .iter()
            .copied()
            .filter(|_| aliases)
            .chain(WRITABLE.iter().map(|f| (f.suffix, f.format)))
            .filter(|(suffix, _)| {
                name.strip_suffix(suffix)
                    .is_some_and(|stem| stem.ends_with('.'))
            })
            .max_by_key(|(suffix, _)| suffix.len())
    }
    pub fn capability(self) -> Option<&'static Capability> {
        WRITABLE.iter().find(|f| f.format == self)
    }
    pub fn tar(self) -> bool {
        matches!(
            self,
            Self::Tar
                | Self::TarGzip
                | Self::TarBzip2
                | Self::TarXz
                | Self::TarZst
                | Self::TarLz4
                | Self::TarLzma
        )
    }
    pub fn stream(self) -> Self {
        match self {
            Self::TarGzip => Self::Gzip,
            Self::TarBzip2 => Self::Bzip2,
            Self::TarXz => Self::Xz,
            Self::TarZst => Self::Zstd,
            Self::TarLz4 => Self::Lz4,
            Self::TarLzma => Self::Lzma,
            format => format,
        }
    }
    pub fn encryption(self) -> bool {
        matches!(self, Self::Zip | Self::Seven | Self::Rar)
    }
    pub fn solid(self) -> bool {
        matches!(self, Self::Seven | Self::Rar)
    }
    pub fn threads(self) -> bool {
        matches!(self, Self::Zip | Self::Seven | Self::Zstd | Self::TarZst)
    }
    pub fn dictionary(self) -> bool {
        matches!(
            self.stream(),
            Self::Seven | Self::Rar | Self::Xz | Self::Lzma
        )
    }
    pub fn comment(self) -> bool {
        self == Self::Zip
    }
    pub fn volume_min(self) -> Option<u64> {
        match self {
            Self::Zip => Some(22),
            Self::Seven | Self::Rar => Some(1),
            _ => None,
        }
    }
    pub fn validate_volume(self, bytes: NonZeroU64) -> Result<()> {
        let min = self
            .volume_min()
            .ok_or_else(|| anyhow::anyhow!("This format does not support volume splitting"))?;
        ensure!(
            bytes.get() >= min,
            "This format requires at least {min} bytes per volume"
        );
        ensure!(
            bytes.get() <= i64::MAX as u64,
            "Volume size exceeds the filesystem offset range"
        );
        Ok(())
    }
    pub fn method(self) -> &'static str {
        self.capability().map_or("CAB", |info| info.method)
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
        let max = format
            .capability()
            .context("Format is read-only")?
            .max_level as u32;
        let z = format.stream() == Zstd;
        let default = match mode {
            "eco" => 2,
            "turbo" | "fastest" => 1,
            "fast" => 3,
            "balanced" | "normal" | "custom" => {
                if z || format == Rar {
                    3
                } else {
                    6
                }
            }
            "smart" => {
                if format == Rar {
                    3
                } else if z {
                    if total > 128 << 20 { 2 } else { 4 }
                } else if total > 256 << 20 {
                    3
                } else {
                    5
                }
            }
            "maximum" => {
                if z {
                    15
                } else if format == Zip {
                    9
                } else {
                    max.saturating_sub(1)
                }
            }
            "ultra" => max,
            _ => bail!("Unknown mode"),
        };
        let fixed = max == 0 || method == "store";
        let mut n = level.unwrap_or(if fixed { 0 } else { default.min(max) });
        ensure!(!fixed || n == 0, "This codec has no level");
        ensure!(
            n <= max && (n != 0 || fixed || matches!(format, Zip | Rar | Gzip | TarGzip)),
            "Unsupported compression level"
        );
        ensure!(
            method != "deflate" || format != Zip || n > 0,
            "ZIP DEFLATE requires a positive compression level"
        );
        let dictionary = budget.dictionary(total, n);
        let workers = match format {
            TarZst | Zstd => {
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
            Zip => budget.fit(if n > 9 { 32 } else { 8 })?,
            _ => 1,
        };
        Ok(Self {
            format,
            level: n,
            workers,
            dictionary,
            sample: format == Zip && mode == "smart" && level.is_none() && method == "auto",
            budget,
        })
    }
    pub fn set_dictionary(&mut self, mib: u32) -> Result<()> {
        ensure!(
            self.format.dictionary(),
            "This format does not expose a dictionary size"
        );
        ensure!(
            mib.is_power_of_two() && mib <= 256,
            "Use a power-of-two dictionary size from 1 to 256 MiB"
        );
        let per_worker = 14 * u64::from(mib) + 32;
        self.workers = self.budget.fit(per_worker)?.min(self.workers);
        self.dictionary = mib << 20;
        Ok(())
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
