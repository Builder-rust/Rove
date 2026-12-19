//! AR and SVR4 newc/CRC CPIO. These adapters never create filesystem entries.
use super::{Sink, Source};
use anyhow::{Context, Result, ensure};
use std::io::{self, Read, Write};

fn padding(writer: &mut impl Write, length: u64, alignment: u64) -> io::Result<()> {
    writer.write_all(&[0; 4][..length.wrapping_neg().rem_euclid(alignment) as usize])
}

fn skip(reader: &mut impl Read, count: u64) -> Result<()> {
    ensure!(
        io::copy(&mut reader.take(count), &mut io::sink())? == count,
        "Truncated archive"
    );
    Ok(())
}

pub(super) fn ar_write<'a, R: Read>(
    files: &'a [Source],
    w: &mut impl Write,
    input: impl Fn(&'a Source) -> R,
) -> Result<()> {
    ensure!(
        files.iter().all(|s| !s.dir),
        "AR accepts files only; select TAR for directories"
    );
    let mut names = Vec::new();
    let table = files
        .iter()
        .map(|s| {
            let offset = names.len();
            names.extend_from_slice(s.name.as_bytes());
            names.extend_from_slice(b"/\n");
            offset
        })
        .collect::<Vec<_>>();
    ensure!(names.len() <= 16 << 20, "AR filename table is too large");
    w.write_all(b"!<arch>\n")?;
    fn header(w: &mut impl Write, name: &str, size: u64) -> Result<()> {
        ensure!(
            name.len() <= 16 && size <= 9_999_999_999,
            "AR member is too large"
        );
        writeln!(
            w,
            "{name:<16}{:<12}{:<6}{:<6}{:<8}{size:<10}`",
            0, 0, 0, "100644"
        )?;
        Ok(())
    }
    if !names.is_empty() {
        header(w, "//", names.len() as u64)?;
        w.write_all(&names)?;
        if names.len() % 2 != 0 {
            w.write_all(b"\n")?;
        }
    }
    for (s, offset) in files.iter().zip(table) {
        header(w, &format!("/{offset}"), s.size)?;
        ensure!(io::copy(&mut input(s), w)? == s.size, "Input size changed");
        if s.size % 2 != 0 {
            w.write_all(b"\n")?;
        }
    }
    Ok(())
}

fn number(bytes: &[u8], radix: u32) -> Result<u64> {
    let value = std::str::from_utf8(bytes)?.trim_end_matches(' ');
    ensure!(
        !value.is_empty() && value.bytes().all(|b| char::from(b).is_digit(radix)),
        "Invalid archive number"
    );
    Ok(u64::from_str_radix(value, radix)?)
}

pub fn ar_read(mut r: impl Read, sink: &mut impl Sink) -> Result<()> {
    let mut signature = [0; 8];
    r.read_exact(&mut signature)?;
    ensure!(&signature == b"!<arch>\n", "Invalid AR signature");
    let mut names = Vec::new();
    let mut header = [0; 60];
    for _ in 0..100_000 {
        if r.read(&mut header[..1])? == 0 {
            return Ok(());
        }
        r.read_exact(&mut header[1..])?;
        ensure!(&header[58..] == b"`\n", "Invalid AR header");
        let size = number(&header[48..58], 10)?;
        let mut member = (&mut r).take(size);
        let raw = std::str::from_utf8(&header[..16])?.trim_end_matches(' ');
        if raw == "//" {
            ensure!(
                names.is_empty() && size <= 16 << 20,
                "Invalid AR filename table"
            );
            member.read_to_end(&mut names)?;
        } else if !matches!(raw, "/" | "/SYM64/" | "__.SYMDEF" | "__.SYMDEF SORTED") {
            let mode = number(&header[40..48], 8)?;
            ensure!(
                matches!(mode & 0o170000, 0 | 0o100000),
                "AR special entry rejected"
            );
            let name = if let Some(length) = raw.strip_prefix("#1/") {
                let length = number(length.as_bytes(), 10)?;
                ensure!(
                    length <= size && length <= 65_536,
                    "Invalid AR filename length"
                );
                let mut name = vec![0; length as usize];
                member.read_exact(&mut name)?;
                String::from_utf8(name)?.trim_end_matches('\0').to_owned()
            } else if let Some(offset) = raw.strip_prefix('/') {
                let offset = usize::try_from(number(offset.as_bytes(), 10)?)?;
                ensure!(
                    offset == 0 || names.get(offset - 1) == Some(&b'\n'),
                    "Invalid AR filename offset"
                );
                let tail = names.get(offset..).context("Invalid AR filename offset")?;
                let length = tail
                    .iter()
                    .take(65_538)
                    .position(|&b| b == b'\n')
                    .context("Invalid AR filename")?;
                std::str::from_utf8(&tail[..length])?
                    .trim_end_matches('/')
                    .to_owned()
            } else {
                raw.trim_end_matches('/').to_owned()
            };
            if !matches!(name.as_str(), "__.SYMDEF" | "__.SYMDEF SORTED") {
                sink.receive(name, Some(member.limit()), false, &mut member)?;
            }
        }
        let left = member.limit();
        skip(&mut member, left)?;
        if size % 2 != 0 {
            let mut pad = [0];
            r.read_exact(&mut pad)?;
            ensure!(&pad == b"\n", "Invalid AR padding");
        }
    }
    anyhow::bail!("Too many AR members")
}

pub(super) fn cpio_write<'a, R: Read>(
    files: &'a [Source],
    w: &mut impl Write,
    input: impl Fn(&'a Source) -> R,
) -> Result<()> {
    fn header(w: &mut impl Write, id: usize, name: &str, size: u64, mode: u32) -> Result<()> {
        ensure!(
            size <= u32::MAX.into(),
            "CPIO newc members must fit in 32 bits"
        );
        let len = name.len() + 1;
        ensure!(len <= 65_536, "CPIO filename is too long");
        write!(
            w,
            "070701{id:08x}{mode:08x}{:08x}{:08x}{:08x}{:08x}{size:08x}{:08x}{:08x}{:08x}{:08x}{len:08x}{:08x}",
            0, 0, 1, 0, 0, 0, 0, 0, 0
        )?;
        w.write_all(name.as_bytes())?;
        w.write_all(&[0])?;
        padding(w, 110 + len as u64, 4)?;
        Ok(())
    }
    for (i, s) in files.iter().enumerate() {
        ensure!(s.name != "TRAILER!!!", "Reserved CPIO filename");
        header(
            w,
            i + 1,
            &s.name,
            s.size,
            if s.dir { 0o040755 } else { 0o100644 },
        )?;
        if !s.dir {
            ensure!(io::copy(&mut input(s), w)? == s.size, "Input size changed");
            padding(w, s.size, 4)?;
        }
    }
    header(w, 0, "TRAILER!!!", 0, 0)
}

struct Sum<R>(R, u32);

impl<R: Read> Read for Sum<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buffer)?;
        for &byte in &buffer[..n] {
            self.1 = self.1.wrapping_add(u32::from(byte));
        }
        Ok(n)
    }
}

pub fn cpio_read(mut r: impl Read, list: bool, sink: &mut impl Sink) -> Result<()> {
    let mut header = [0; 110];
    for _ in 0..=100_000 {
        r.read_exact(&mut header)?;
        let crc = &header[..6] == b"070702";
        ensure!(crc || &header[..6] == b"070701", "Unsupported CPIO header");
        let field = |i: usize| number(&header[6 + i * 8..14 + i * 8], 16);
        let mode = field(1)?;
        let links = field(4)?;
        let size = field(6)?;
        let len = field(11)?;
        let sum = field(12)? as u32;
        ensure!((1..=65_536).contains(&len), "Invalid CPIO filename length");
        let mut name = vec![0; len as usize];
        r.read_exact(&mut name)?;
        ensure!(
            name.pop() == Some(0) && !name.contains(&0),
            "Invalid CPIO filename"
        );
        skip(&mut r, (110 + len).wrapping_neg() % 4)?;
        let name = String::from_utf8(name)?;
        if name == "TRAILER!!!" {
            ensure!(size == 0, "Invalid CPIO trailer");
            let mut buffer = [0; 8192];
            let mut padding = 0;
            loop {
                let n = r.read(&mut buffer)?;
                if n == 0 {
                    return Ok(());
                }
                padding += n;
                ensure!(
                    padding <= 1 << 20 && buffer[..n].iter().all(|&b| b == 0),
                    "Unexpected data after CPIO trailer"
                );
            }
        }
        let directory = mode & 0o170000 == 0o040000;
        ensure!(
            directory || (mode & 0o170000 == 0o100000 && links == 1),
            "CPIO links and special entries are disabled"
        );
        let name = name.strip_prefix("./").unwrap_or(&name);
        let member = (&mut r).take(size);
        let mut reader = Sum(member, 0);
        if !(directory && matches!(name, "" | ".")) {
            sink.receive(name.to_owned(), Some(size), directory, &mut reader)?;
        }
        let left = reader.0.limit();
        if list {
            skip(&mut reader.0, left)?;
        } else {
            ensure!(
                left == 0 && (!crc || reader.1 == sum),
                "CPIO data or checksum mismatch"
            );
        }
        skip(&mut r, size.wrapping_neg() % 4)?;
    }
    anyhow::bail!("Too many CPIO members")
}
