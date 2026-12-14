#![no_main]
use archive_core::{Action, Options, run};
use libfuzzer_sys::fuzz_target;
use std::sync::atomic::AtomicBool;
fuzz_target!(|b: &[u8]| {
    if b.is_empty() || b.len() > 1024 * 1024 {
        return;
    }
    let names = [
        "a.zip",
        "a.7z",
        "a.tar",
        "a.tar.zst",
        "a.gz",
        "a.xz",
        "a.lz4",
        "a.rar",
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(names[b[0] as usize % names.len()]);
    std::fs::write(&path, &b[1..]).unwrap();
    let opt = Options {
        memory_mb: 64,
        limit: 1 << 20,
        ..Default::default()
    };
    let _ = run(
        Action::Test,
        &[path],
        None,
        &opt,
        &AtomicBool::new(false),
        |_| {},
    );
});
