# Independent interoperability checks

Use Python 3.12 or newer and the Windows Rust build tools. Run these commands from the repository root in PowerShell.

```powershell
. ./dev.ps1
cargo build --release --locked -p archive-cli
python -m pip install --only-binary=:all: --target .tools/testdeps -r tests/requirements.txt
python tests/interop.py
```

The Python packages are test dependencies only. The script creates a local helper under `target/qa/interop-driver` with a separate Cargo target. It builds offline after the release CLI has populated the Cargo cache. On Windows, use a local filesystem supporting junctions. Generated test data lives in temporary directories under `target/qa`. The script removes each fixture directory after the case finishes.

- Password tests call the same Rust engine used by the desktop and CLI via [driver.rs](driver.rs). Fresh random test passwords travel through a pipe to the helper. This exercises the shared API independently of the interactive password prompt. The tests check both reading and writing WinZip AES-256 ZIP with pyzipper and verify failure on missing credentials, incorrect credentials and altered authentication tags.
- python-lz4 checks both directions with standard LZ4 frames. Inputs include empty data, short files, multiblock payloads, optional checksums and truncated frames.
- Python's zipfile checks names, hashes, CRC and mixed storage methods for a large Smart ZIP requested with four threads. On machines exposing a single logical core, resource limits can reduce that worker count.
- Negative tests check that malformed data and disallowed links fail cleanly and leave no published extraction directory. On Windows, a temporary junction points to a sibling fixture inside the same disposable test directory.
- [Test-Interop.ps1](../benchmarks/Test-Interop.ps1) provides additional cross-checks with 7-Zip and the Windows archive tools.
