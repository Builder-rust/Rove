use super::*;
use rar_rs::{ArchiveReader, ErrorCode, ExtractOptions, OpenOptions, RarError};

const MAX_KDF_STRENGTH: u8 = 20;

pub(super) fn open_options(password: Option<&str>) -> OpenOptions {
    let options = OpenOptions::new().max_kdf_strength(MAX_KDF_STRENGTH);
    match password {
        Some(password) => options.password(password),
        None => options,
    }
}

fn password_error(error: RarError) -> anyhow::Error {
    match error.code() {
        ErrorCode::Encrypted => PasswordError::Required.into(),
        ErrorCode::WrongPassword => PasswordError::Incorrect.into(),
        _ => error.into(),
    }
}

pub(super) fn open(archive: &Path, password: Option<&str>) -> Result<ArchiveReader> {
    let reader = ArchiveReader::open_with(archive, open_options(password))
        .map_err(password_error)
        .context("Could not open RAR archive")?;
    check_catalog(&reader)?;
    Ok(reader)
}

fn check_catalog(reader: &ArchiveReader) -> Result<()> {
    ensure!(
        !reader.catalog_truncated() && reader.truncated_service().is_none(),
        "RAR archive is truncated"
    );
    ensure!(
        !reader.main_header_damaged()
            && !reader.end_header_damaged()
            && !reader.salvage_damaged()
            && !reader.any_damaged(),
        "RAR archive has damaged headers"
    );
    Ok(())
}

pub(super) fn read(job: &mut Job, archive: &Path, budget: Budget) -> Result<()> {
    let mut reader = open(archive, job.opt.password.as_deref())?;
    let mut ids = Vec::new();
    let mut method = None;
    for reference in reader.entries() {
        let entry = reference.metadata();
        let name = entry.name().to_owned();
        let size = entry.size();
        job.index.insert(&name)?;
        job.p.total = job.p.total.checked_add(size).context("RAR size overflow")?;
        ensure!(job.p.total <= job.opt.limit, "Extraction limit exceeded");
        if method.is_none() {
            method = Some(entry.method_name());
            job.p.algorithm = entry.method_name().into();
        } else if method != Some(entry.method_name()) {
            job.p.algorithm = "RAR · mixed".into();
        }
        job.entries.push(Entry {
            name,
            size,
            directory: entry.is_dir(),
        });
        ids.push(reference.id());
        if job.entries.len().is_multiple_of(128) {
            job.tick()?;
        }
    }
    job.p.entries = job.entries.len();
    job.index = Index::default();
    if job.action == Action::List {
        return Ok(());
    }

    let memory = budget.mb << 20;
    // This backend ties its packed allocation cap to max_unpacked_bytes.
    // Leave room for the packed and decrypted buffers and the dictionary.
    let options = ExtractOptions {
        max_unpacked_bytes: Some(job.opt.limit.min(memory / 4)),
        max_total_unpacked_bytes: Some(job.opt.limit),
        max_metadata_bytes: Some((memory / 4).min(64 << 20)),
        max_dict_size: Some(memory / 4),
        max_kdf_strength: MAX_KDF_STRENGTH,
        threads: Some(1),
        ..Default::default()
    };
    let mut root = job.root.take();
    for (index, id) in ids.into_iter().enumerate() {
        job.tick()?;
        let entry = &job.entries[index];
        let mut output = if let Some(tree) = &mut root {
            tree.create(&guard::safe(&entry.name)?, entry.directory)?
        } else {
            None
        };
        if entry.directory {
            continue;
        }
        let mut sink = io::sink();
        let destination: &mut dyn Write = match output.as_mut() {
            Some(file) => file,
            None => &mut sink,
        };
        let written = reader
            .copy_entry_to_with_options(id, destination, options.clone())
            .map_err(password_error)
            .context("Could not decode RAR entry")?;
        ensure!(written == entry.size, "RAR entry size mismatch");
        destination.flush()?;
        job.p.done = job
            .p
            .done
            .checked_add(written)
            .context("RAR data overflow")?;
        job.p.name.clone_from(&entry.name);
    }
    check_catalog(&reader)?;
    Ok(())
}
