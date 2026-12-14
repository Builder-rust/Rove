# Rove v0.1.0-beta.1 Security Report

## Threat Model & Extraction Hardening

- **Untrusted Archive Names (`archive-security`)**: All entry paths are normalized and validated component-by-component. Traversal (`..`), drive/UNC prefixes, control characters, trailing spaces/dots, Windows reserved device names (`CON`, `NUL`, `PRN`, `AUX`, `COM0-9`, `LPT0-9`), alternate data streams (`:`), and case-folded collisions are rejected.
- **No Links or Special Files**: Symbolic links, hardlinks, Windows junctions, and reparse points are rejected during both archive creation and extraction (`ancestors` / `check` inspect `symlink_metadata` and `FILE_ATTRIBUTE_REPARSE_POINT`).
- **Staged Atomic Publication**: Extraction writes into a randomly named sibling staging directory using create-new file creation and publishes via same-volume rename / no-clobber persistence. Failed or cancelled operations drop staging directories without overwriting existing files.
- **Resource & Bomb Limits**: Default caps enforce 100,000 entries, 16 MiB cumulative path bytes, 4,096 bytes per path, 64 path components, and 64 GiB total expanded output (configurable via `--limit-mb`).

## Dependency & Licensing Audit

- `scripts/audit.py --offline` audited all 92 external packages in `Cargo.lock` against the RustSec advisory database: **0 vulnerabilities, 0 warnings**.
- `rar-rs v0.22.0` is pure Rust under `BSD-2-Clause` with no external `unrar` binary dependency.

## Verification

- `archive-core` system suite: 19/19 non-ignored tests passed (`zip_slip_and_damage`, `mismatched_or_duplicate_records_are_rejected`, `extract_here_checks_all_conflicts_before_publish`, `cancellation_and_limits`, `zip_aes`, `encrypted_zip_edit_preserves_password_protection`, `rar_round_trip`, `rar_password_round_trip`, `verified_7z_volumes_cross_the_signature_boundary`, `publish_extraction_to_a_long_windows_path`, etc.).
- Independent RAR5 round-trip verified between `rove.exe`, WinRAR `Rar.exe` `7.20`, and 7-Zip `26.01` with matching SHA-256 file hashes.
