# Reproducing the Windows checks

Build the release binaries first and run from the repository root. The scripts create a unique folder under `target/qa` and leave it available for inspection. Use a local disk with adequate free space.

## WinRAR head-to-head

See [WinRAR vs. Rove](WINRAR.md) for results. The comparison uses 64-bit Python 3.13+, local release binaries, the installed `WinRAR.exe`, and the original [Silesia ZIP](https://sun.aei.polsl.pl/~sdeor/corpus/silesia.zip). It checks the ZIP digest before using any data. The desktop check runs in an interactive Windows session and requires PowerShell 5.1 or newer. Run the commands sequentially.

```powershell
python ./benchmarks/Measure-WinRAR.py C:\bench\silesia.zip
python ./benchmarks/Measure-WinRAR.py C:\bench\silesia.zip --suite read
./benchmarks/Measure-WinRAR-Desktop.ps1
```

Each run prints its own results directory. `raw.csv` and `desktop.csv` include trial zero (warmup); the report excludes it. `metadata.json` records executable hashes and fixture manifests. Use a local disk with at least 2 GiB free. The script retains the fixture inputs and shared archives; it removes each temporary extraction after verification. For encrypted ZIPs the script uses a public test password; it does not take any real protected archive as input.

## Other checks

Use PowerShell 7.2 or newer for these checks.

```powershell
./benchmarks/Test-Interop.ps1
./benchmarks/Measure-Zip.ps1 -Runs 3
./benchmarks/Measure-Desktop.ps1 -Runs 3
```

The scripts default to the release binaries and `$env:ProgramFiles/7-Zip/7z.exe`. Supply `-Rove`, `-Desktop` or `-SevenZip` to select a different build. The ZIP benchmark uses Windows inbox tar.exe as the libarchive ZIP baseline. To add a licensed WinRAR installation explicitly supply `-WinRAR 'C:\Program Files\WinRAR\WinRAR.exe'`. To run one workload instead of the generated sets, pass `-Corpus` with a trusted, link-free, nonempty directory, e.g. a local unpacked Silesia corpus. Every tool and iteration retains its archive and extracted tree, including warmup. A large corpus may require many times its input size in free space. No downloads take place.

## What is timed

- The generated logs contain one JSON Lines file with 4,096 different sensor readings repeated 64 times. The mixed set contains 256 small CSVs, the release CLI executable and a ZIP with 8 MiB of seeded pseudorandom bytes. The latter checks how each policy handles incompressible input inside an archive.
- Each tool gets one untimed warmup pair, then repeated creation and extraction in rotating order. The host filesystem cache stays enabled. Before each workload, SHA-256 checksums of all input files prime the cache. After each extraction the script compares the full sorted list of file paths and SHA-256 checksums outside the timed region. Any mismatch stops measurement.
- Times include process startup, file enumeration, Smart sampling, codec work, progress formatting, I/O and process exit. Throughput uses the uncompressed input size. There is no forced filesystem cache flush. The programs may differ in durability guarantees. Rove calls sync_all before publishing the archive.
- Rove uses `--mode smart` or `--mode balanced` with `--threads 1`. 7-Zip uses `-tzip -mm=Deflate -mx=5 -mmt=1`. Windows bsdtar uses `-acf` with a .zip filename and its default settings. Optional WinRAR uses `-afzip -m3 -mt1`. Archive compression levels have different meanings between implementations. Compare byte counts together with timings. A speed comparison at matched size would require a separate sweep of levels.
- `raw.csv` contains one record per measured process. Wall time uses a high-resolution stopwatch. CPU time comes from the child process. The utilization percentage divides CPU time by wall time and logical processor count. Short runs can be distorted by CPU clock granularity. The parent polls the working set high-water mark and current private bytes at roughly 10 ms intervals. Values are maxima observed during the run, in bytes. Final spikes may be missed. Blank fields indicate unavailable counters. Child processes of the measured process are excluded.
- `host.json` records the CPU, OS, .NET memory availability, executable hash, versions and the time to invoke `rove --version`. The desktop measurement opens the built GUI with no file argument and closes that instance normally. Leave the window untouched during each run. `desktop.csv` records elapsed time to a responsive top-level window titled Rove, which can precede a complete paint, then measures process CPU and memory after a two-second settling period and a five-second idle interval. It includes the first launch. Startup depends on the OS cache and graphics stack.

## Interoperability

Use a recent 7-Zip with Zstandard extraction support and a Windows bsdtar with --zstd support. The script exercises both directions between 7-Zip and Rove for ZIP, 7z, TAR, GZIP and XZ, plus PowerShell Expand-Archive for ZIP. For TAR.ZST it uses 7-Zip as a reader and bsdtar as a writer. LZ4 uses a self round trip. The fixture includes empty entries, Unicode names and contents, and deterministic random data. The negative cases require a failing process exit and check for unsafe or partial output. The tests never run extracted files.

On this machine Windows inbox tar.exe 3.8.9 skipped a Japanese filename in both the Rove and 7-Zip ZIPs. The Rove ZIP carried the UTF-8 flag. Both 7-Zip and PowerShell Expand-Archive preserved the filename and file contents, so the Windows tar.exe ZIP timing uses ASCII paths.


Pass `-Zip64` to Test-Interop.ps1 for the opt-in 4 GiB + 65,537 byte single-entry ZIP64 check. Allow at least 10 GiB free and extra time to hash the input and output. The fixture is generated by extending a file on disk and writing a nonzero tail past the 4 GiB boundary. Rove creates and extracts the archive and 7-Zip verifies its contents.
