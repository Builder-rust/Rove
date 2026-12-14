//! Local test bridge for the password API. Never shipped with Rove.
//! The CLI reads its hidden prompt from a real console, which CI lacks.
use archive_core::{Action, Options, run};
use std::{env, io, path::PathBuf, sync::atomic::AtomicBool};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let action = match args.next().as_deref().and_then(|s| s.to_str()) {
        Some("create") => Action::Create,
        Some("extract") => Action::Extract,
        Some("test") => Action::Test,
        _ => return Err("Bad test operation".into()),
    };
    let input = PathBuf::from(args.next().ok_or("Missing input")?);
    let destination = args.next().map(PathBuf::from);
    let mut password = String::new();
    io::stdin().read_line(&mut password)?;
    let opts = Options {
        password: Some(password.trim_end().to_owned()),
        ..Options::default()
    };
    run(
        action,
        &[input],
        destination.as_deref(),
        &opts,
        &AtomicBool::new(false),
        |_| {},
    )?;
    Ok(())
}
