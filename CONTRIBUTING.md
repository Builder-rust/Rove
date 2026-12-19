# Contributing to Rove

Thanks for helping improve Rove. For bugs and feature ideas, use [GitHub Issues](https://github.com/Builder-rust/Rove/issues). Include your Rove version, Windows version, and what you expected to happen. Share only synthetic or redistributable test data. Report suspected vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## Set up and check a change

Use stable Rust with the x64 MSVC target, Visual C++ Build Tools, a Windows SDK, and PowerShell 7. If you have the optional project-local Rust setup, dot-source `.\dev.ps1` before running Cargo. Run these checks from the repository root:

```powershell
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --workspace --release
```

For archive changes, include a round trip, invalid-input tests, and tests for applicable resource limits or cancellation. When practical, verify compatibility with an independent reader. With 7-Zip installed, run `.\benchmarks\Test-Interop.ps1`. The optional ZIP64 integration test requires several GiB of temporary space:

```powershell
cargo test --locked -p archive-core --release --test system zip64 -- --ignored
```

Keep extraction on the shared validation and staging path. Keep ordinary archive operations offline. When changing dependencies, review native dependencies, license notices, and lockfile advisories; see [dependency review](docs/dependencies/README.md).

## Send a pull request

Keep the change focused and explain what you tested. For desktop changes, include useful before/after screenshots if they contain no personal paths or data. By submitting a contribution, you agree that it is provided under the [MIT license](LICENSE). Do not include passwords, private archives, personal information, or third-party material that cannot be redistributed.

## Maintainer release checks

Build both binaries from the exact reviewed source using `.\installer\Build-RoveRelease.ps1` and check the result with `.\installer\Verify-RoveBuild.ps1`. Don't replace a recorded executable with one from a different build. Authenticode signing changes the file hash, so record and verify signatures and final artifact digests separately where applicable. Follow the [Windows build workflow](.github/workflows/windows-release.yml) for dependency auditing, packaging, and clean-install validation. Publish only the verified files and their matching checksum manifest.
