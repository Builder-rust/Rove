#![no_main]
use libfuzzer_sys::fuzz_target;
fuzz_target!(|name: &str| {
    if let Ok(path) = archive_security::safe(name) {
        assert!(path.is_relative());
        assert!(
            path.components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        );
        assert!(!name.contains(':'));
    }
});
