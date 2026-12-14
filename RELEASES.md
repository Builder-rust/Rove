# Rove 0.1.0 developer preview

Windows x64, 14 December 2026. Unsigned local build.

- Native Rust desktop and CLI share streaming compression, extraction, listing, integrity tests, cancellation and resource controls.
- Six Create tabs with format-aware controls, staged testing, ZIP AES-256 and comments, plus solid 7z.
- ZIP, 7z, RAR, TAR, TAR.ZST, GZIP, XZ and LZ4 round trips. 7z volumes support decimal sizes, presets and opening from `.7z.001`. Split ZIP volumes support `.zip.001`, `.zip.002` style sets.
- ZIP size estimates, verified conversion, and a native virtual archive browser with folder navigation, search and sorting.
- Portable ZIP and per-user Inno Setup installer. Classic Explorer integration is optional. The modern menu requires a trusted signed identity package.

## Known limits

Use a new output path. In-place editing is tested for ZIP and RAR delete, rename and comment operations. Recovery records, RAR1.3/1.4 editing, restoration of links, special files, ACLs and original timestamps remain outside this preview. Encrypted 7z and RAR content/header encryption are supported. ZIP size estimates are advisory. Some PAX extensions and legacy LZ4 streams are unsupported. Use GZIP, XZ and LZ4 for single files. Speed and memory use depend on the workload.

Windows may warn about an unsigned publisher. Verify the checksums from a trusted source and keep system protections enabled. See README.md for installation, usage and build commands.
