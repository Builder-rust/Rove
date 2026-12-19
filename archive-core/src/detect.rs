use super::*;
use std::io::{Seek, SeekFrom};

pub(super) fn signature(bytes: &[u8]) -> Option<Format> {
    use Format::*;
    let magic: &[(&[u8], Format)] = &[
        (b"PK\x03\x04", Zip),
        (b"PK\x05\x06", Zip),
        (b"PK\x07\x08", Zip),
        (b"7z\xbc\xaf\x27\x1c", Seven),
        (b"Rar!\x1a\x07\x00", Rar),
        (b"Rar!\x1a\x07\x01\x00", Rar),
        (b"\x1f\x8b\x08", Gzip),
        (b"\xfd7zXZ\x00", Xz),
        (b"\x28\xb5\x2f\xfd", Zstd),
        (b"\x04\x22\x4d\x18", Lz4),
        (b"!<arch>\n", Ar),
        (b"070701", Cpio),
        (b"070702", Cpio),
        (b"MSCF", Cab),
    ];
    if let Some((_, format)) = magic.iter().find(|(magic, _)| bytes.starts_with(magic)) {
        return Some(*format);
    }
    if bytes.starts_with(b"BZh") && bytes.get(3).is_some_and(|v| (b'1'..=b'9').contains(v)) {
        return Some(Bzip2);
    }
    if bytes.len() >= 512 {
        let checksum = std::str::from_utf8(&bytes[148..156])
            .ok()
            .and_then(|s| u32::from_str_radix(s.trim_matches([' ', '\0']), 8).ok());
        let sum = bytes[..512]
            .iter()
            .enumerate()
            .map(|(i, &b)| u32::from(if (148..156).contains(&i) { b' ' } else { b }))
            .sum::<u32>();
        if checksum == Some(sum) {
            return Some(Tar);
        }
    }
    // LZMA-Alone has no magic. Require valid properties, a conventional
    // dictionary size and the range coder's zero lead byte. Decode still
    // checks the full header, dictionary budget and end marker/declared size.
    if bytes.len() >= 18 && bytes[0] < 225 && bytes[13] == 0 {
        let dictionary = u32::from_le_bytes(bytes[1..5].try_into().unwrap());
        if dictionary >= 4096
            && (dictionary.is_power_of_two()
                || dictionary
                    .checked_mul(2)
                    .is_some_and(|n| n.is_multiple_of(3) && (n / 3).is_power_of_two()))
        {
            return Some(Lzma);
        }
    }
    None
}

pub(super) fn kind(reader: &mut (impl Read + Seek), name: &Path) -> Result<Format> {
    let mut bytes = Vec::with_capacity(512);
    reader.take(512).read_to_end(&mut bytes)?;
    reader.rewind()?;
    signature(&bytes)
        .or_else(|| {
            // Preserve support for structurally validated self-extracting ZIP
            // containers. Only the ZIP parser reads them; nothing executes.
            (bytes.starts_with(b"MZ")
                && Format::suffix(name, true).is_some_and(|(_, f)| f == Format::Zip))
            .then_some(Format::Zip)
        })
        .or_else(|| {
            (bytes.len() == 512
                && bytes.iter().all(|&b| b == 0)
                && Format::suffix(name, true).is_some_and(|(_, f)| f == Format::Tar))
            .then_some(Format::Tar)
        })
        .context("Unrecognized or unsupported archive content")
}

struct Bounded<R> {
    inner: R,
    remaining: u64,
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        if self.remaining == 0 {
            return if self.inner.read(&mut [0])? == 0 {
                Ok(0)
            } else {
                Err(io::Error::other("Archive output limit exceeded"))
            };
        }
        let max = self.remaining.min(buffer.len() as u64) as usize;
        let read = self.inner.read(&mut buffer[..max])?;
        self.remaining -= read as u64;
        Ok(read)
    }
}

pub(super) fn unpack_stream(
    job: &mut Job,
    file: File,
    format: Format,
    archive: &Path,
    budget: Budget,
) -> Result<()> {
    let cap = job.opt.limit.saturating_add(128 << 20);
    let mut input: Box<dyn Read> = Box::new(file);
    let mut format = format;
    let file = archive
        .file_name()
        .and_then(|n| n.to_str())
        .context("Invalid archive name")?;
    let mut stem = file;
    for layer in 0..3 {
        if matches!(format, Format::Tar | Format::Ar | Format::Cpio) {
            return read_tape(job, input, format, cap);
        }
        let decoder = archive_codecs::decode(format, input, budget.mb >> layer)?;
        let mut reader = Bounded {
            inner: decoder,
            remaining: cap,
        };
        let mut prefix = Vec::with_capacity(512);
        (&mut reader).take(512).read_to_end(&mut prefix)?;
        let detected = signature(&prefix).or_else(|| {
            (prefix.len() == 512
                && prefix.iter().all(|&b| b == 0)
                && Format::suffix(Path::new(stem), true)
                    .is_some_and(|(_, f)| f.tar() && f.stream() == format))
            .then_some(Format::Tar)
        });
        input = Box::new(io::Cursor::new(prefix).chain(reader));
        if let Some((ext, named_format)) = Format::suffix(Path::new(stem), true)
            && named_format == format
            && stem.len() > ext.len() + 1
        {
            stem = &stem[..stem.len() - ext.len() - 1];
        }
        match detected {
            Some(inner) if matches!(inner, Format::Tar | Format::Ar | Format::Cpio) => {
                return read_tape(job, input, inner, cap);
            }
            Some(inner) if inner.capability().is_some_and(|f| f.stream) => format = inner,
            _ => {
                let name = if stem == file {
                    format!("{file}.out")
                } else {
                    stem.to_owned()
                };
                return job.receive(name, None, false, &mut input);
            }
        }
    }
    bail!("Too many nested compression layers")
}

fn read_tape(job: &mut Job, reader: impl Read, format: Format, cap: u64) -> Result<()> {
    let mut reader = Bounded {
        inner: reader,
        remaining: cap,
    };
    match format {
        Format::Tar => archive_formats::tar_read(&mut reader, job)?,
        Format::Ar => archive_formats::ar_read(&mut reader, job)?,
        Format::Cpio => archive_formats::cpio_read(&mut reader, job.action == Action::List, job)?,
        _ => unreachable!(),
    }
    Ok(())
}

pub(super) fn apk_signing_block(mut file: &File, central_start: u64) -> Result<bool> {
    if central_start < 16 {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(central_start - 16))?;
    let mut marker = [0; 16];
    file.read_exact(&mut marker)?;
    Ok(&marker == b"APK Sig Block 42")
}
