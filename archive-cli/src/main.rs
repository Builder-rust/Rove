use archive_core::{Action, Options};
use clap::{Args, Parser, Subcommand};
use std::{path::PathBuf, sync::atomic::AtomicBool, time::Instant};
#[derive(Parser)]
#[command(name = "rove", version, about = "Rove • offline archive manager")]
struct Cli {
    #[command(subcommand)]
    command: Command,
    #[arg(long, global = true, help = "Prompt privately for an archive password")]
    password: bool,
    #[arg(
        long,
        global = true,
        conflicts_with = "password",
        help = "Read one UTF-8 archive password line from a private pipe"
    )]
    password_stdin: bool,
    #[arg(
        long,
        global = true,
        default_value_t = 0,
        help = "Maximum workers (0 selects automatically)"
    )]
    threads: usize,
    #[arg(long, global = true, default_value_t = 256)]
    memory_mb: u64,
    #[arg(long, global = true, default_value_t = 65536)]
    limit_mb: u64,
}
#[derive(Subcommand)]
enum Command {
    /// Create an archive. The output extension determines its format.
    Create(Create),
    /// Safely extract into a new directory.
    Extract {
        archive: PathBuf,
        destination: PathBuf,
    },
    /// List sizes and paths.
    List { archive: PathBuf },
    /// Decode and check integrity without writing any files.
    Test { archive: PathBuf },
    /// Show writable formats, encoder capabilities, and recognized read aliases.
    Formats,
    /// Modify supported ZIP or RAR archive members and comments.
    Modify(Modify),
}
#[derive(Args)]
struct Modify {
    archive: PathBuf,
    #[arg(long)]
    delete: Vec<String>,
    #[arg(long, value_parser = parse_rename)]
    rename: Vec<(String, String)>,
    #[arg(long)]
    comment: Option<String>,
}
fn parse_rename(value: &str) -> Result<(String, String), String> {
    let (old, new) = value.split_once('=').ok_or("Rename must use OLD=NEW")?;
    if old.is_empty() || new.is_empty() {
        return Err("Rename names cannot be empty".into());
    }
    Ok((old.to_owned(), new.to_owned()))
}
#[derive(Args)]
struct Create {
    output: PathBuf,
    #[arg(required = true)]
    inputs: Vec<PathBuf>,
    #[arg(long,default_value="smart",value_parser=["smart","fastest","fast","normal","maximum","ultra","balanced","eco","turbo","custom"])]
    mode: String,

    #[arg(long)]
    level: Option<u32>,
    /// Dictionary MiB (power of two, budget permitting): 7z, RAR, XZ and LZMA.
    #[arg(long)]
    dictionary_mib: Option<u32>,
    #[arg(long, default_value = "auto")]
    method: String,
    #[arg(long)]
    solid: bool,
    /// Encrypt 7z or RAR headers and filenames. Supply a password privately.
    #[arg(long)]
    encrypt_names: bool,
    /// Maximum bytes per volume (ZIP, RAR, 7z).
    #[arg(long, conflicts_with = "volume_size")]
    volume_bytes: Option<std::num::NonZeroU64>,
    /// Maximum volume size with a unit, e.g. "3.9 GB" or "1.5 TiB".
    #[arg(long, value_parser = volume_size)]
    volume_size: Option<std::num::NonZeroU64>,
    /// Verify the staged archive before publishing it.
    #[arg(long)]
    verify: bool,
    /// ZIP archive comment, up to 65,535 UTF-8 bytes.
    #[arg(long)]
    comment: Option<String>,
}

fn volume_size(input: &str) -> Result<std::num::NonZeroU64, String> {
    let input = input.trim();
    let unit_start = input
        .find(|c: char| c.is_ascii_alphabetic())
        .ok_or("Include a unit such as MB or GiB")?;
    let (number, unit) = input.split_at(unit_start);
    let &(_, multiplier) = archive_core::SIZE_UNITS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(unit))
        .ok_or("Choose B, KB, MB, GB, TB, KiB, MiB, GiB or TiB")?;
    archive_core::parse_size(number, ".", multiplier)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "Enter a size before the unit".into())
}
fn main() -> anyhow::Result<()> {
    let c = Cli::parse();
    let mut opt = Options {
        memory_mb: c.memory_mb,
        limit: c
            .limit_mb
            .checked_mul(1 << 20)
            .ok_or_else(|| anyhow::anyhow!("Limit overflow"))?,
        ..Default::default()
    };
    opt.threads = c.threads;
    if c.password_stdin {
        use std::io::{BufRead, IsTerminal, Read};
        anyhow::ensure!(
            !std::io::stdin().is_terminal(),
            "For an interactive prompt use --password"
        );
        let mut pass = String::new();
        std::io::stdin().lock().take(4097).read_line(&mut pass)?;
        anyhow::ensure!(pass.len() <= 4096, "Password line is too long");
        if pass.ends_with('\n') {
            pass.pop();
            if pass.ends_with('\r') {
                pass.pop();
            }
        }
        opt.password = Some(pass);
    }
    if c.password {
        opt.password = Some(rpassword::prompt_password("Archive password: ")?);
    }
    let mut volume_bytes = None;
    let mut verify = false;
    let (action, inputs, output) = match c.command {
        Command::Formats => {
            for info in archive_core::WRITABLE {
                let f = info.format;
                println!(
                    ".{:<9} {:<23} {:<9} max-level={:<2} volumes={} encryption={} names={} solid={} workers={} dictionary={} comment={}",
                    info.suffix,
                    info.category,
                    info.method,
                    info.max_level,
                    f.volume_min().is_some(),
                    f.encryption(),
                    f.solid(),
                    f.solid(),
                    f.threads(),
                    f.dictionary(),
                    f.comment()
                );
            }
            for (suffix, format) in archive_core::READ_ALIASES {
                println!(".{suffix:<9} read-only ({format:?})");
            }
            return Ok(());
        }
        Command::Modify(m) => {
            let renames = m
                .rename
                .iter()
                .map(|(old, new)| (old.as_str(), new.as_str()))
                .collect::<Vec<_>>();
            let comment = m.comment.as_deref().map(str::as_bytes);
            if m.archive
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("zip"))
            {
                archive_core::modify_zip(
                    &m.archive,
                    opt.password.as_deref(),
                    &m.delete,
                    &renames,
                    comment,
                )?;
            } else if m
                .archive
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("rar"))
            {
                archive_core::modify_rar(
                    &m.archive,
                    opt.password.as_deref(),
                    &m.delete,
                    &renames,
                    comment,
                )?;
            } else {
                anyhow::bail!("Modification is currently supported only for ZIP and RAR archives");
            }
            eprintln!("OK  modified {}", m.archive.display());
            return Ok(());
        }
        Command::Create(a) => {
            opt.mode = a.mode;

            opt.level = a.level;
            opt.dictionary_mib = a.dictionary_mib;
            opt.method = a.method;
            opt.solid = a.solid;
            opt.encrypt_names = a.encrypt_names;
            opt.comment = a.comment;
            volume_bytes = a.volume_bytes.or(a.volume_size);
            verify = a.verify;
            (Action::Create, a.inputs, Some(a.output))
        }
        Command::Extract {
            archive,
            destination,
        } => (Action::Extract, vec![archive], Some(destination)),
        Command::List { archive } => (Action::List, vec![archive], None),
        Command::Test { archive } => (Action::Test, vec![archive], None),
    };
    let start = Instant::now();
    let mut last = None;
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    ctrlc::set_handler(move || flag.store(true, std::sync::atomic::Ordering::Relaxed))?;
    let notify = |p: &archive_core::Progress| {
        if last.is_none_or(|t: Instant| t.elapsed().as_millis() > 180) {
            eprintln!("{action:?}  {} bytes  {}  {}", p.done, p.algorithm, p.name);
            last = Some(Instant::now());
        }
    };
    let r = if let Some(bytes) = volume_bytes {
        archive_core::create_volumes(
            &inputs,
            output.as_deref().unwrap(),
            &opt,
            &cancel,
            bytes,
            verify,
            notify,
        )?
    } else if action == Action::Create {
        archive_core::create(
            &inputs,
            output.as_deref().unwrap(),
            &opt,
            &cancel,
            verify,
            notify,
        )?
    } else {
        archive_core::run(action, &inputs, output.as_deref(), &opt, &cancel, notify)?
    };
    if action == Action::List {
        for e in r.entries {
            println!("{:>12}  {}", e.size, e.name);
        }
    }
    eprintln!(
        "OK  {} entries  {} bytes processed  {} archive bytes  {:.3}s",
        r.stats.entries,
        r.stats.done,
        r.stats.archive_bytes,
        start.elapsed().as_secs_f64()
    );
    Ok(())
}
