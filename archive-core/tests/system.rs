use anyhow::Result;
use archive_core::{Action, Action::*, Options, Report, run};
use std::{
    fs,
    io::Write,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
fn go(a: Action, p: &Path, out: Option<&Path>, opt: &Options) -> Result<Report> {
    run(a, &[p.into()], out, opt, &AtomicBool::new(false), |_| {})
}

#[test]
fn verified_zip_keeps_its_comment_and_drops_cancelled_output() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let inputs = [dir.path().join("first"), dir.path().join("second")];
    fs::write(&inputs[0], vec![0x55; 3 << 20])?;
    fs::write(&inputs[1], vec![0xA5; 3 << 20])?;
    let options = Options {
        threads: 2,
        comment: Some("archive comment — 検証".into()),
        ..Default::default()
    };
    let stopped = dir.path().join("stopped.zip");
    let cancel = AtomicBool::new(false);
    let result = archive_core::create(&inputs, &stopped, &options, &cancel, true, |p| {
        if p.algorithm == "Verifying" {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(result.is_err() && !stopped.exists());
    cancel.store(false, Ordering::Relaxed);
    let complete = dir.path().join("complete.zip");
    archive_core::create(&inputs, &complete, &options, &cancel, true, |_| {})?;
    let zip = zip::ZipArchive::new(fs::File::open(complete)?)?;
    assert_eq!(zip.comment(), options.comment.unwrap().as_bytes());
    Ok(())
}

#[test]
fn verified_7z_volumes_cross_the_signature_boundary() -> Result<()> {
    use std::num::NonZeroU64;
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("Unicode – 検証.txt");
    let original = b"Split data stays intact";
    fs::write(&source, original)?;
    let archive = dir.path().join("test.7z");
    let options = Options::default();
    archive_core::create_volumes(
        std::slice::from_ref(&source),
        &archive,
        &options,
        &AtomicBool::new(false),
        NonZeroU64::new(11).unwrap(),
        true,
        |_| {},
    )?;
    assert!(!archive.exists());
    let first = dir.path().join("test.7z.001");
    let second = dir.path().join("test.7z.002");
    assert_eq!(fs::metadata(&first)?.len(), 11);
    assert_eq!(fs::metadata(&second)?.len(), 11);
    assert!(go(Test, &second, None, &options).is_err());
    let output = dir.path().join("unpacked");
    go(Extract, &first, Some(&output), &options)?;
    assert_eq!(
        fs::read(output.join(source.file_name().unwrap()))?,
        original
    );
    fs::remove_file(second)?;
    assert!(go(Test, &first, None, &options).is_err());
    Ok(())
}
#[test]
fn containers() -> Result<()> {
    for (ext, solid) in [
        ("zip", false),
        ("7z", true),
        ("7z", false),
        ("tar", false),
        ("tar.gz", false),
        ("tar.bz2", false),
        ("tar.xz", false),
        ("tar.zst", false),
        ("tar.lz4", false),
        ("tar.lzma", false),
        ("cpio", false),
    ] {
        let dir = tempfile::tempdir()?;
        let d = dir.path();
        let src = d.join("src");
        fs::create_dir_all(src.join("空"))?;
        let name = "ü".repeat(75);
        fs::write(src.join(&name), [13; 7777])?;
        fs::write(src.join("empty"), [])?;
        fs::write(src.join("b"), [14; 60000])?;
        let z = d.join(format!("t.{ext}"));
        let out = d.join("unpacked");
        let opt = Options {
            solid,
            ..Default::default()
        };
        go(Create, &src, Some(&z), &opt)?;
        assert_eq!(go(List, &z, None, &opt)?.entries.len(), 5, "{ext}");
        go(Test, &z, None, &opt)?;
        go(Extract, &z, Some(&out), &opt)?;
        assert!(out.join("src/空").is_dir());
        assert_eq!(fs::read(out.join("src").join(name))?, [13; 7777]);
        assert_eq!(fs::read(out.join("src/b"))?, [14; 60000]);
        assert!(out.join("src/empty").is_file());
    }
    Ok(())
}
#[test]
fn streams() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let d = dir.path();
    for ext in ["gz", "bz2", "xz", "zst", "lz4", "lzma"] {
        let src = d.join("data");
        let z = d.join(format!("data.{ext}"));
        let out = d.join(ext);
        let opt = Options::default();
        fs::write(&src, [0x57; 250000])?;
        go(Create, &src, Some(&z), &opt)?;
        let listing = go(List, &z, None, &opt)?;
        assert_eq!(listing.entries[0].size, 250000);
        assert_eq!(listing.stats.total, 250000);
        assert!(
            go(
                List,
                &z,
                None,
                &Options {
                    limit: 100,
                    ..Default::default()
                }
            )
            .is_err()
        );
        go(Extract, &z, Some(&out), &opt)?;
        assert_eq!(fs::read(out.join("data"))?, [0x57; 250000]);
        let mut bytes = fs::read(&z)?;
        bytes.truncate(bytes.len() - 8);
        fs::write(&z, bytes)?;
        assert!(go(Test, &z, None, &opt).is_err(), "{ext}");
    }
    Ok(())
}
#[test]
fn split_zip_round_trip() -> Result<()> {
    use std::num::NonZeroU64;
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("split.txt");
    let original = vec![b'x'; 4096];
    fs::write(&source, &original)?;
    let archive = dir.path().join("split.zip");
    let options = Options {
        method: "store".into(),
        password: Some("test pass".into()),
        ..Options::default()
    };
    archive_core::create_volumes(
        std::slice::from_ref(&source),
        &archive,
        &options,
        &AtomicBool::new(false),
        NonZeroU64::new(512).unwrap(),
        true,
        |_| {},
    )?;
    let first = dir.path().join("split.z01");
    assert!(first.is_file());
    let out = dir.path().join("out");
    go(Extract, &first, Some(&out), &options)?;
    assert_eq!(fs::read(out.join("split.txt"))?, original);
    go(Test, &archive, None, &options)?;
    for item in fs::read_dir(dir.path())? {
        let item = item?;
        if item.file_name().to_string_lossy().starts_with("split.") && item.path() != source {
            assert!(item.metadata()?.len() <= 512);
        }
    }
    fs::remove_file(dir.path().join("split.z02"))?;
    assert!(go(Test, &archive, None, &options).is_err());
    Ok(())
}

#[test]
fn rar_and_numbered_zip_cancel_before_publication() -> Result<()> {
    use std::num::NonZeroU64;
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("source.txt");
    fs::write(&source, b"publication check")?;
    let inputs = std::slice::from_ref(&source);
    for extension in ["rar", "zip"] {
        let output = dir.path().join(format!("cancelled.{extension}"));
        let cancel = AtomicBool::new(false);
        let options = Options::default();
        let notify = |p: &archive_core::Progress| {
            if p.algorithm == "Verifying" {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        };
        let result = if extension == "rar" {
            archive_core::create(inputs, &output, &options, &cancel, true, notify)
        } else {
            archive_core::create_volumes(
                inputs,
                &output,
                &options,
                &cancel,
                NonZeroU64::new(128).unwrap(),
                true,
                notify,
            )
        };
        assert!(result.is_err());
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    }
    Ok(())
}

#[test]
fn encrypted_zip_edit_preserves_password_protection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("before.txt");
    let archive = dir.path().join("protected.zip");
    let options = Options {
        password: Some("fixture password".into()),
        ..Default::default()
    };
    fs::write(&source, b"fixture")?;
    go(Create, &source, Some(&archive), &options)?;
    let original = fs::read(&archive)?;
    assert!(archive_core::modify_zip(&archive, None, &[], &[], Some(b"comment")).is_err());
    assert_eq!(fs::read(&archive)?, original);
    archive_core::modify_zip(
        &archive,
        options.password.as_deref(),
        &[],
        &[("before.txt", "after.txt")],
        Some(b"edited"),
    )?;
    assert!(archive_core::encrypted(&archive)?);
    assert!(go(Test, &archive, None, &Options::default()).is_err());
    let output = dir.path().join("extracted");
    go(Extract, &archive, Some(&output), &options)?;
    assert_eq!(fs::read(output.join("after.txt"))?, b"fixture");
    Ok(())
}

#[test]
fn rar_round_trip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("rar-data.txt");
    fs::write(&source, b"rar-rs round trip")?;
    let archive = dir.path().join("round-trip.rar");
    let out = dir.path().join("unpacked");
    let options = Options::default();
    go(Create, &source, Some(&archive), &options)?;
    assert!(archive.is_file());
    assert_eq!(go(List, &archive, None, &options)?.entries.len(), 1);
    go(Test, &archive, None, &options)?;
    go(Extract, &archive, Some(&out), &options)?;
    assert_eq!(fs::read(out.join("rar-data.txt"))?, b"rar-rs round trip");
    Ok(())
}

#[test]
fn zip_modify_round_trip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let archive = dir.path().join("modify.zip");
    let first = dir.path().join("delete.txt");
    let second = dir.path().join("rename.txt");
    fs::write(&first, b"delete")?;
    fs::write(&second, b"rename")?;
    archive_core::run(
        Create,
        &[first, second],
        Some(&archive),
        &Options::default(),
        &AtomicBool::new(false),
        |_| {},
    )?;
    archive_core::modify_zip(
        &archive,
        None,
        &["delete.txt".into()],
        &[("rename.txt", "renamed.txt")],
        Some(b"modified comment"),
    )?;
    let report = go(List, &archive, None, &Options::default())?;
    assert_eq!(report.entries.len(), 1);
    assert_eq!(report.entries[0].name, "renamed.txt");
    Ok(())
}

#[test]
fn rar_modify_round_trip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let first = dir.path().join("first.txt");
    let second = dir.path().join("second.txt");
    fs::write(&first, b"first")?;
    fs::write(&second, b"second")?;
    let archive = dir.path().join("edit.rar");
    archive_core::run(
        Create,
        &[first, second],
        Some(&archive),
        &Options::default(),
        &AtomicBool::new(false),
        |_| {},
    )?;
    archive_core::modify_rar(
        &archive,
        None,
        &["first.txt".into()],
        &[("second.txt", "renamed.txt")],
        Some(b"edited comment"),
    )?;
    let report = go(List, &archive, None, &Options::default())?;
    assert_eq!(report.entries.len(), 1);
    assert_eq!(report.entries[0].name, "renamed.txt");
    Ok(())
}

#[test]
fn rar_password_round_trip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("rar-password.txt");
    fs::write(&source, b"encrypted rar payload")?;
    let archive = dir.path().join("encrypted.rar");
    let out = dir.path().join("unpacked");
    let options = Options {
        password: Some("test password".into()),
        encrypt_names: true,
        ..Default::default()
    };
    go(Create, &source, Some(&archive), &options)?;
    assert!(archive.is_file());
    assert!(matches!(
        go(List, &archive, None, &Options::default())
            .err()
            .unwrap()
            .downcast_ref(),
        Some(archive_core::PasswordError::Required)
    ));
    go(Test, &archive, None, &options)?;
    go(Extract, &archive, Some(&out), &options)?;
    assert_eq!(
        fs::read(out.join("rar-password.txt"))?,
        b"encrypted rar payload"
    );
    let wrong = Options {
        password: Some("wrong password".into()),
        ..Default::default()
    };
    assert!(matches!(
        go(Test, &archive, None, &wrong)
            .err()
            .unwrap()
            .downcast_ref(),
        Some(archive_core::PasswordError::Incorrect)
    ));
    Ok(())
}

#[test]
fn zip_aes() -> Result<()> {
    let d = tempfile::tempdir()?;
    let input = d.path().join("a");
    let z = input.with_extension("zip");
    fs::write(&input, b"hello encrypted world")?;
    let mut opt = Options {
        password: Some("example test password".into()),
        ..Default::default()
    };
    go(Create, &input, Some(&z), &opt)?;
    assert!(archive_core::encrypted(&z)?);
    go(List, &z, None, &Options::default())?;
    go(Test, &z, None, &opt)?;
    opt.password = Some("wrong".into());
    assert!(go(Test, &z, None, &opt).is_err());
    Ok(())
}
#[test]
fn cancellation_and_limits() -> Result<()> {
    let d = tempfile::tempdir()?;
    let src = d.path().join("data");
    let z = src.with_extension("zip");
    let out = d.path().join("result");
    fs::write(&src, vec![0; 2 << 20])?;
    let opt = Options::default();
    let cancel = AtomicBool::new(false);
    assert!(
        run(
            Create,
            std::slice::from_ref(&src),
            Some(&z),
            &opt,
            &cancel,
            |p| {
                if p.done > 0 {
                    cancel.store(true, Ordering::Relaxed)
                }
            }
        )
        .is_err()
    );
    assert!(!z.exists());
    assert_eq!(fs::read_dir(d.path())?.count(), 1);
    assert!(
        go(
            Create,
            &src,
            Some(&z),
            &Options {
                memory_mb: 1,
                ..Default::default()
            }
        )
        .is_err()
    );
    go(Create, &src, Some(&z), &opt)?;
    assert!(
        go(
            Extract,
            &z,
            Some(&out),
            &Options {
                limit: 1024,
                ..Default::default()
            }
        )
        .is_err()
    );
    assert!(!out.exists());
    Ok(())
}
#[test]
fn zip_slip_and_damage() -> Result<()> {
    for name in [
        "../bad",
        "/bad",
        "C:/bad",
        "folder/nul.txt",
        "x:y",
        "a\\..\\bad",
        "safe",
    ] {
        let t = tempfile::tempdir()?;
        let d = t.path();
        let z = d.join("test.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&z)?);
        w.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )?;
        w.write_all(b"abcde")?;
        w.finish()?;
        if name == "safe" {
            let mut b = fs::read(&z)?;
            let i = b.windows(5).position(|s| s == b"abcde").unwrap();
            b[i] ^= 1;
            fs::write(&z, b)?;
        }
        let out = d.join("out");
        assert!(
            go(Extract, &z, Some(&out), &Options::default()).is_err(),
            "{name}"
        );
        assert!(!out.exists() && !d.join("bad").exists());
    }
    Ok(())
}
#[test]
fn varied_lossless_payloads() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let d = dir.path();
    let src = d.join("inputs");
    fs::create_dir(&src)?;
    let mut x = 398463u32;
    for i in 0..32 {
        let data = (0..i * i * 151)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect::<Vec<_>>();
        fs::write(src.join(i.to_string()), data)?;
    }
    let z = d.join("test.zip");
    let out = d.join("out");
    let o = Options::default();
    go(Create, &src, Some(&z), &o)?;
    go(Extract, &z, Some(&out), &o)?;
    for i in 0..32 {
        let n = i.to_string();
        assert_eq!(
            fs::read(src.join(&n))?,
            fs::read(out.join("inputs").join(n))?
        )
    }
    Ok(())
}
#[test]
fn independent_entry_workers_and_cancel() -> Result<()> {
    let d = tempfile::tempdir()?;
    let source = d.path().join("payload");
    fs::create_dir(&source)?;
    let n = 2 << 20;
    for tag in 0..5u8 {
        fs::write(source.join(format!("{tag}")), vec![tag; n])?;
    }
    let archive = d.path().join("workers.zip");
    let opt = Options {
        threads: 4,
        ..Default::default()
    };
    go(Create, &source, Some(&archive), &opt)?;
    assert!(!archive_core::encrypted(&archive)?);
    let out = d.path().join("out");
    let max_threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    let cancel = AtomicBool::new(false);
    let result = run(
        Extract,
        std::slice::from_ref(&archive),
        Some(&out),
        &opt,
        &cancel,
        |p| {
            if p.done > 0 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(result.is_err() && cancel.load(Ordering::Relaxed));
    assert!(!out.exists());
    assert_eq!(fs::read_dir(d.path())?.count(), 2);
    let r = go(Extract, &archive, Some(&out), &opt)?;
    assert_eq!(r.stats.workers, max_threads);
    assert_eq!(r.stats.done, 5 * n as u64);
    for tag in 0..5u8 {
        assert_eq!(
            fs::read(out.join("payload").join(format!("{tag}")))?,
            vec![tag; n]
        );
    }
    let mut damaged = fs::read(&archive)?;
    let payload = damaged
        .windows(4)
        .rposition(|x| x == b"PK\x03\x04")
        .unwrap();
    let offset = |i| u16::from_le_bytes([damaged[payload + i], damaged[payload + i + 1]]) as usize;
    let body = payload + 30 + offset(26) + offset(28);
    damaged[body + 6] ^= 0x55;
    fs::write(&archive, damaged)?;
    let incomplete = d.path().join("failed");
    assert!(go(Extract, &archive, Some(&incomplete), &opt).is_err());
    assert!(!incomplete.exists());
    assert_eq!(fs::read_dir(d.path())?.count(), 3);
    Ok(())
}

#[cfg(windows)]
#[test]
fn publish_extraction_to_a_long_windows_path() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let long = directory.path().join("a".repeat(130)).join("b".repeat(130));
    fs::create_dir_all(&long)?;
    let source = long.join("日本語.txt");
    fs::write(&source, b"long path fixture")?;
    let archive = long.join("long.zip");
    let destination = long.join("unpacked");
    let options = Options::default();
    go(Create, &source, Some(&archive), &options)?;
    go(Extract, &archive, Some(&destination), &options)?;
    assert_eq!(
        fs::read(destination.join("日本語.txt"))?,
        b"long path fixture"
    );
    Ok(())
}

#[test]
fn extract_here_checks_all_conflicts_before_publish() -> Result<()> {
    let d = tempfile::tempdir()?;
    let dest = d.path().join("here");
    fs::create_dir(&dest)?;
    let items = ["first", "second"].map(|name| d.path().join(name));
    for input in &items {
        fs::write(input, b"new")?;
    }
    let z = dest.join("items.zip");
    let opt = Options::default();
    let flag = AtomicBool::new(false);
    run(Create, &items, Some(&z), &opt, &flag, |_| {})?;
    fs::write(dest.join("second"), b"keep me")?;
    assert!(archive_core::extract_here(&z, &opt, &flag, |_| {}).is_err());
    assert!(!dest.join("first").exists());
    assert_eq!(fs::read(dest.join("second"))?, b"keep me");
    fs::remove_file(dest.join("second"))?;
    archive_core::extract_here(&z, &opt, &flag, |_| {})?;
    for name in ["first", "second"] {
        assert_eq!(fs::read(dest.join(name))?, b"new");
    }
    assert_eq!(fs::read_dir(dest)?.count(), 3);
    Ok(())
}

#[test]
fn mismatched_or_duplicate_records_are_rejected() -> Result<()> {
    let d = tempfile::tempdir()?;
    let archive = d.path().join("entries.zip");
    let mut z = zip::ZipWriter::new(fs::File::create(&archive)?);
    for name in ["abc123", "def456"] {
        z.start_file(name, zip::write::SimpleFileOptions::default())?;
        z.write_all(b"test")?;
    }
    z.finish()?;
    let original = fs::read(&archive)?;
    for count in 1..=2 {
        let mut bytes = original.clone();
        let positions: Vec<_> = bytes
            .windows(6)
            .enumerate()
            .filter_map(|(i, x)| (x == b"def456").then_some(i))
            .collect();
        assert_eq!(positions.len(), 2);
        for pos in positions.into_iter().take(count) {
            bytes[pos..pos + 6].copy_from_slice(b"abc123");
        }
        fs::write(&archive, bytes)?;
        assert!(go(List, &archive, None, &Options::default()).is_err());
        assert!(go(Test, &archive, None, &Options::default()).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "writes a 4 GiB logical file, run explicitly for ZIP64"]
fn zip64() -> Result<()> {
    let d = tempfile::tempdir()?;
    let src = d.path().join("data");
    let z = src.with_extension("zip");
    let size = (1u64 << 32) + 100;
    fs::File::create(&src)?.set_len(size)?;
    let opt = Options {
        level: Some(1),
        ..Default::default()
    };
    go(Create, &src, Some(&z), &opt)?;
    assert_eq!(go(Test, &z, None, &opt)?.stats.done, size);
    Ok(())
}
