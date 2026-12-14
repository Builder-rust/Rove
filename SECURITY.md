# Security and integrity report

Rove `0.1.0-beta.1` is an unsigned public beta. Keep backups of important files. Report security issues privately to the repository owner with the version, operating system and a minimal synthetic reproducer. Do not attach real passwords or private archives.

## Extraction policy

- Archive entry names are treated as untrusted. Paths are relative and component-validated after normalizing both separator styles. Empty components, traversal, drive and UNC paths, control characters, trailing dots/spaces, common device names, Windows alternate streams and case-folded duplicates are rejected. Directories and regular files are the only outputs. Link targets and archive ACLs are never installed.
- Creation walks without following links. Extraction uses a randomly named sibling staging directory and create-new files. Parent directories are checked for symlinks and Windows reparse points. Existing destinations are rejected. Completion uses a same-volume rename or no-clobber persistence. The app never executes extracted programs, recursively expands nested archives or silently overwrites files.
- Use a trusted, local destination directory. A process able to mutate that directory concurrently may race path-based checks. These checks are not a sandbox against other processes. An interrupted process or OS crash can leave temporary files. Normal errors and cooperative cancellation drop staging files.
- Limits include 100,000 entries, 16 MiB cumulative name bytes, 4,096 bytes per path, 64 components and by default 64 GiB expanded data. The copy loop checks both actual and declared lengths with checked totals. Limit oversized jobs with --limit-mb. TAR metadata and padding have additional limits. Budget estimates and decoder dictionary limits are not a hard cap on process memory, time or disk usage.
- Integrity tests decode payloads and verify checksums supplied by the enabled libraries. Plain TAR provides header checks only. Individual 7z streams can omit checksums. CRC does not prove origin or protect against deliberate replacement. For important data, verify a trusted SHA-256 digest.
- ZIP AES-256 uses the zip crate's standard implementation. Encrypted 7z (AES-256, optional header/filename encryption) and RAR5 (file and header encryption via `rar-rs`) are supported. Passwords are entered through a modal or private terminal prompt. For ZIP, file names, sizes and directory structure remain visible. Passwords and plaintext can be present in process memory. Use a strong unique password.

## Review status

See rustsec.json and sbom.cdx.json in the binary distribution or docs/dependencies in source. The inventory includes build dependencies. Known advisories and licenses are reviewed separately from runtime tests. Neither static checks nor test coverage certify safety. A comprehensive independent security review is still outstanding.

The tests exercise Unicode and empty paths, bad names, corrupted archives, resource limits, password failure, cancellation, temporary cleanup and ZIP64. Fuzz targets exercise path normalization and decoding. Test with synthetic files and reduced limits in an isolated development directory.
