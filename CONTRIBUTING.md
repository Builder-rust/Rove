# Contributing to Rove

Use stable Rust with the x64 MSVC target, the Visual C++ build tools and a Windows SDK. Keep new application code in Rust. Development scripts can use PowerShell or Python. Keep the desktop app and CLI offline and free of advertisements, tracking and paid features.

Run `cargo fmt --all --check`, `cargo clippy --workspace --release --all-targets --no-deps -- -D warnings`, `cargo test --workspace --release` and `cargo build --workspace --release`. Run `./benchmarks/Test-Interop.ps1` with PowerShell 7 and 7-Zip installed. Run the optional large-file test with `cargo test -p archive-core --release --test system zip64 -- --ignored`. Allow several GiB of temporary disk space.

For new formats include a round trip, external reader if available, malformed inputs, resource limits and cancellation tests. All extraction must flow through the shared path validator and staging logic. Review licenses, lockfile advisories and native code on dependency changes. See docs/dependencies/README.md. Send patches under the MIT license. Avoid submitting private data or third-party corpora without redistribution rights.

On Linux with Rust nightly and cargo-fuzz, run `cargo +nightly fuzz run paths -- -max_total_time=60` and `cargo +nightly fuzz run archives -- -max_total_time=60 -timeout=10 -rss_limit_mb=512`. For archive seeds prepend a single selector byte 0 through 6 in the order given in fuzz_targets/archives.rs. Keep generated files local.
