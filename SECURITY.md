# Rove security policy

## Report a vulnerability privately

Open the repository's [Security tab](https://github.com/Builder-rust/Rove/security). If GitHub offers **Report a vulnerability**, use that private form. If the form is unavailable and you already have an established private channel to a maintainer, use it instead. Please do not post vulnerability details in a public issue or pull request.

Include the affected Rove version, Windows version, a short description of the impact, and enough detail for maintainers to reproduce the issue safely with synthetic data. Do not send real passwords, keys, private archives, or personal information.

## Verify downloads

Use [the official GitHub Releases page](https://github.com/Builder-rust/Rove/releases), and compare the installer SHA-256 with the checksum manifest for that exact release. A checksum is an integrity check, not a substitute for a verified publisher signature. For an unsigned prerelease, keep Windows security protections enabled and do not bypass warnings. See the [installation instructions](README.md#install-on-windows).

## Extract archives safely

- Use a trusted local destination. The normal extraction path rejects unsafe entry names and does not restore links, special files, or archive ACLs. Rove does not run extracted programs or recursively expand nested archives.
- Use a separate output path and keep backups. Extraction stages output before publishing it and rejects existing destinations. Don't let another process mutate the destination concurrently: path checks are not a sandbox against that process. Interruptions such as OS crashes can leave temporary files.
- Treat decoder budgets and extraction limits as safeguards, not guarantees about total memory, runtime, or disk use. The CLI accepts `--limit-mb` to lower the expanded-data limit for a job.
- Archive integrity tests verify checksums that a format actually stores. Plain TAR checks headers, not file payloads. CRC checks do not authenticate the origin of an archive.
- ZIP AES protects file contents, but not file names, sizes, or directory structure. Other supported encryption options are format-dependent. Use a strong unique password; passwords and plaintext can be present in process memory during operations.

## Review status

See the [dependency review](docs/dependencies/README.md) and the inventory shipped with applicable releases. Automated tests and dependency checks are useful but do not certify safety. A comprehensive independent security review is still outstanding.
