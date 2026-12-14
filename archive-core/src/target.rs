//! Bounded, best-effort size advice for independently compressed ZIP entries.
use super::{Action, Index, Job, Options, Progress, scan};
use anyhow::{Context, Result, ensure};
use flate2::{Compression, write::DeflateEncoder};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    num::NonZeroU64,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

const PROFILES: &[(&str, u32)] = &[("turbo", 1), ("balanced", 6), ("maximum", 9)];
const WINDOW: usize = 64 << 10;
const MAX_SAMPLES: u64 = 16;

pub struct ZipEstimate {
    pub profile: &'static str,
    pub predicted_bytes: u64,
    pub target_bytes: u64,
    pub samples: u64,
}

pub fn estimate_zip_size(
    inputs: &[PathBuf],
    output: &Path,
    options: &Options,
    target: NonZeroU64,
    cancel: &AtomicBool,
    mut notify: impl FnMut(&Progress),
) -> Result<ZipEstimate> {
    let mut job = Job {
        opt: options,
        cancel,
        notify: &mut notify,
        p: Progress {
            algorithm: "Estimating".into(),
            ..Progress::default()
        },
        entries: Vec::new(),
        index: Index::default(),
        root: None,
        buf: Vec::new(),
        action: Action::Create,
    };
    let sources = scan(inputs, &mut job, output)?;
    let total = job.p.total;
    let count = total.div_ceil(WINDOW as u64).min(MAX_SAMPLES);
    // Container overhead is itself an approximation; include space for the
    // local and central headers, UTF-8 paths, ZIP64 and AES metadata.
    let overhead = sources.iter().try_fold(98u64, |size, source| {
        let per_entry =
            100 + 2 * source.name.len() as u64 + if options.password.is_some() { 56 } else { 0 };
        size.checked_add(per_entry)
            .context("ZIP estimate exceeds the supported size")
    })?;
    let mut sizes = [u128::from(overhead); 3];
    let mut block = [0u8; WINDOW];
    let mut source_start = 0u64;
    let mut files = sources.iter().filter(|s| s.size > 0);
    let mut source = files.next();
    // Evenly spaced byte strata weight large inputs proportionally without
    // sampling every file. Samples never cross an entry boundary.
    for i in 0..count {
        let start = (u128::from(total) * u128::from(i) / u128::from(count)) as u64;
        let end = (u128::from(total) * u128::from(i + 1) / u128::from(count)) as u64;
        let midpoint = start + (end - start) / 2;
        while let Some(file) = source {
            if midpoint - source_start < file.size {
                break;
            }
            source_start += file.size;
            source = files.next();
        }
        let source = source.context("Input size changed during estimation")?;
        let sample_size = source.size.min(WINDOW as u64);
        let offset = (midpoint - source_start)
            .saturating_sub(sample_size / 2)
            .min(source.size - sample_size);
        job.tick()?;
        let mut file = File::open(&source.path)?;
        ensure!(
            file.metadata()?.len() == source.size,
            "Input size changed during estimation"
        );
        file.seek(SeekFrom::Start(offset))?;
        let sample = &mut block[..sample_size as usize];
        file.read_exact(sample)?;
        for (index, &(_, level)) in PROFILES.iter().enumerate() {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(level));
            encoder.write_all(sample)?;
            let compressed = encoder.finish()?.len();
            sizes[index] += u128::from(end - start) * compressed as u128 / u128::from(sample_size);
        }
        job.p.done = end;
        job.tick()?;
    }
    let wanted = u128::from(target.get());
    let recommended = sizes
        .iter()
        .position(|&bytes| bytes <= wanted)
        .unwrap_or_else(|| {
            sizes
                .iter()
                .enumerate()
                .min_by_key(|(_, bytes)| *bytes)
                .unwrap()
                .0
        });
    Ok(ZipEstimate {
        profile: PROFILES[recommended].0,
        predicted_bytes: sizes[recommended]
            .try_into()
            .context("ZIP estimate exceeds the supported size")?,
        target_bytes: target.get(),
        samples: count,
    })
}
