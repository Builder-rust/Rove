# Archive engine review

Reviewed on 13 December 2026. This is a source and documentation review. No 7-Zip source was copied. The upstream code was available, so no binary reverse engineering was needed. Performance suggestions below are hypotheses for the benchmark suite.

## What to borrow from 7-Zip's design

| Upstream implementation | Consequence for the Rust engine |
| --- | --- |
| [LzmaEnc.c](https://github.com/ip7z/7zip/blob/main/C/LzmaEnc.c#L60-L106) normalizes dictionary size against the expected input size. [Lzma2Enc.c](https://github.com/ip7z/7zip/blob/main/C/Lzma2Enc.c#L215-L315) assigns threads to coders and blocks, deriving an automatic parallel block size from four dictionary lengths with bounds and alignment. | Size the dictionary for the bytes in the current block. Limit workers by useful blocks and available memory. Avoid giving every file a full CPU pool. |
| [LzFind.c](https://github.com/ip7z/7zip/blob/main/C/LzFind.c#L348-L455) allocates history, lookahead, a hash table and cyclic references. Binary trees use two child slots per position. [LzFindMt.c](https://github.com/ip7z/7zip/blob/main/C/LzFindMt.c) coordinates free and filled buffers with semaphores. | Budget for all match-finder structures. Use [LzmaOptions::get_memory_usage](https://docs.rs/lzma-rust2/latest/lzma_rust2/struct.LzmaOptions.html#method.get_memory_usage) in KiB for a single encoder, add buffers and multiply by concurrent encoders. Bound queue depth. |
| [Alloc.c](https://github.com/ip7z/7zip/blob/main/C/Alloc.c) separates large allocations. [InBuffer.cpp](https://github.com/ip7z/7zip/blob/main/CPP/7zip/Common/InBuffer.cpp) refills a reusable block for sequential reads. | Stream file content through reusable buffers. Compare larger buffers with the cost of extra memory and slower cancellation before changing defaults. |
| [7zIn.cpp](https://github.com/ip7z/7zip/blob/main/CPP/7zip/Archive/7z/7zIn.cpp#L1619-L1654) checks header offset, size, file bounds and CRC before interpreting the next header. | Check arithmetic and cap metadata independently of output size. Enforce limits during parsing whenever the library permits. |
| [7zUpdate.cpp](https://github.com/ip7z/7zip/blob/main/CPP/7zip/Archive/7z/7zUpdate.cpp#L2573-L2584) groups files by count and bytes. [7zExtract.cpp](https://github.com/ip7z/7zip/blob/main/CPP/7zip/Archive/7z/7zExtract.cpp) maps files to coded groups, starts at the group boundary, and checks defined file CRCs. | A solid group can improve compression across similar files but costs extra decoding to reach a late entry. Decode once per group for full extraction. Measure random access separately. Drain readers to check integrity and compare round trips with SHA-256. CRC detects accidental corruption and offers no proof of authenticity. |

Use an independently installed 7-Zip as a compatibility reference. Its [license](https://github.com/ip7z/7zip/blob/main/DOC/License.txt) varies by component and includes unRAR restrictions. Keep RAR out of the initial implementation.

## Candidate libraries

Versions below are releases observed in the linked publication histories. Release dates are a maintenance signal only. Use the workspace lockfile and build-specific notices for the actual shipped dependency graph. MIT / Apache means a choice of MIT or Apache-2.0.

| Candidate and release | Date | License | Assessment |
| --- | --- | --- | --- |
| [zip 9.9.0](https://docs.rs/crate/zip/9.9.0) | Nov 28 | MIT | The [zip2 repository](https://github.com/zip-rs/zip2) publishes as `zip`. Prefer Stored and DEFLATE for interoperability. Restrict features to required decoders. |
| [flate2 1.1.11](https://docs.rs/crate/flate2/1.1.11) | Nov 6 | MIT / Apache | [Streaming DEFLATE and gzip](https://github.com/rust-lang/flate2-rs). Check feature unification when selecting miniz_oxide or zlib-rs. Both are Rust implementations. |
| [sevenz-rust2 0.28.0](https://docs.rs/crate/sevenz-rust2/0.28.0) | Dec 11 | Apache-2.0 | [Rust 7z container](https://github.com/hasenbanck/sevenz-rust2) with Copy and LZMA2. [Reader limits](https://docs.rs/sevenz-rust2/latest/sevenz_rust2/struct.ArchiveReader.html#method.new_with_memory_limit) apply individually to metadata and decoder models. Keep separate limits for expanded data. |
| [lzma-rust2 0.26.0](https://docs.rs/crate/lzma-rust2/0.26.0) | Nov 25 | Apache-2.0 | [Native LZMA2 and XZ](https://github.com/hasenbanck/lzma-rust2). The optimization feature includes unsafe code and assembly. |
| [tar 0.4.46](https://docs.rs/crate/tar/0.4.46) | May 18 | MIT / Apache | Stream entries, reject links and special files, and layer compression separately. TAR header checksums do not cover file contents. |
| [zstd 0.14.5](https://docs.rs/crate/zstd/0.14.5) | Nov 24 | BSD-3-Clause | [Default bindings](https://github.com/gyscos/zstd-rs) use native C via zstd-sys. For TAR.ZST set [decoder window bounds](https://docs.rs/zstd/latest/zstd/stream/read/struct.Decoder.html#method.window_log_max). The zstdmt feature enables encoder workers. |
| [lz4_flex 0.14.2](https://docs.rs/crate/lz4_flex/0.14.2) | Nov 15 | MIT | Prefer the [framed streaming API](https://github.com/PSeitz/lz4_flex) for future LZ4 support. Keep LZ4 out of ordinary ZIP. |
| [egui](https://docs.rs/crate/egui/0.38.0) and [eframe 0.38.0](https://docs.rs/crate/eframe/0.38.0) | Dec 1 | MIT / Apache | [Native UI](https://github.com/emilk/egui). Request repaints from progress events, and measure renderer footprint in the target environment. |
| [Rayon 1.12.0](https://docs.rs/crate/rayon/1.12.0) | Apr 14 | MIT / Apache | [Local pools](https://github.com/rayon-rs/rayon) can parallelize independent jobs. Bound pending results when the writer must preserve order. |
| [windows 0.101.0](https://docs.rs/crate/windows/0.101.0) | Nov 30 | MIT / Apache | [Microsoft bindings](https://github.com/microsoft/windows-rs) for Win32 metrics and shell APIs. Enable only required API families. |

## Security checks for updates

- [ZIP](https://rustsec.org/packages/zip.html) has advisories on link handling, AES verification, oversized legacy decoder allocations and conflicting entry names. Use a patched release, validate each destination, and test truncated and empty encrypted entries before offering AES. The [stream reader fix](https://rustsec.org/advisories/RUSTSEC-2026-0548.html) is in 9.0.5 on the 9.x line.
- [sevenz-rust2](https://rustsec.org/advisories/RUSTSEC-2026-0624.html) fixed destination escapes in 0.21.1. The [older sevenz-rust](https://rustsec.org/advisories/RUSTSEC-2026-0246.html) is unmaintained. [TAR](https://rustsec.org/packages/tar.html) fixed symlink permission changes and PAX size handling in 0.4.45.
- [Zstandard context reuse](https://rustsec.org/advisories/RUSTSEC-2026-0391.html) requires a patched version such as 0.14.3 or later. Discard interrupted encoder state. [LZ4 block decoding](https://rustsec.org/advisories/RUSTSEC-2026-0041.html) had an invalid offset issue. The advisory excludes frame APIs.
- These are selected advisories. Run [cargo audit](https://github.com/rustsec/rustsec/tree/main/cargo-audit) against each release lockfile and review native library versions separately. Test extraction limits against actual bytes written, including inputs whose declared size is inaccurate.

## Existing applications and measurement priorities

[Arca](https://github.com/Crasnec/arca) documents filename policy, extraction caps and explicit overwrite options. [Squash](https://github.com/qtrcipher/squash/releases) already shares one Rust engine across CLI and GUI and supports cooperative cancellation. [ArchiveRclick](https://github.com/kirinonakar/ArchiveRclick) offers portable Windows integration with bundled 7-Zip and libarchive runtimes. Their project descriptions establish useful feature baselines. No comparative speed data was inferred from them.

The first useful comparison is Smart versus fixed DEFLATE on identical mixed files. Include discovery, sampling, compression and finalization. Report both archive size and wall time, then verify extraction independently. For 7z, match dictionary, solid grouping and thread count before comparing. Record peak working set and private bytes independently, since dictionary estimates cannot predict total process memory.
