#![cfg_attr(windows, windows_subsystem = "windows")]
//! Lightweight Windows frontend. No resident helper process or background service.
#[cfg(windows)]
mod win32;
#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    let verb = args.next();
    let ok = match verb.as_ref().and_then(|s| s.to_str()) {
        Some("--create" | "--advanced" | "--create-zip" | "--create-7z") => {
            let verb = verb.as_ref().and_then(|s| s.to_str()).unwrap_or_default();
            let format = if verb == "--create-zip" { "zip" } else { "7z" };
            let paths = args.map(std::path::PathBuf::from).collect();
            win32::create::run(
                std::ptr::null_mut(),
                paths,
                format,
                matches!(verb, "--create-zip" | "--create-7z"),
            )
        }
        Some(
            "--extract" | "--extract-here" | "--extract-folder" | "--extract-separate" | "--test"
            | "--test-selected" | "--convert",
        ) => {
            use win32::operation::Mode;
            let mode = match verb.as_ref().and_then(|s| s.to_str()) {
                Some("--extract") => Mode::Extract,
                Some("--extract-here") => Mode::Here,
                Some("--extract-folder" | "--extract-separate") => Mode::Folder,
                Some("--convert") => Mode::Convert,
                _ => Mode::Test,
            };
            let mut pipe = false;
            let paths: Vec<_> = args
                .filter_map(|arg| {
                    if arg == "--password-stdin" {
                        pipe = true;
                        None
                    } else {
                        Some(std::path::PathBuf::from(arg))
                    }
                })
                .collect();
            if paths.is_empty() {
                win32::native_ui::error(std::ptr::null_mut(), "Choose an archive first.");
                false
            } else if pipe && paths.len() != 1 {
                win32::native_ui::error(
                    std::ptr::null_mut(),
                    "A private password pipe requires exactly one archive.",
                );
                false
            } else {
                paths
                    .into_iter()
                    .all(|path| win32::operation::run(std::ptr::null_mut(), path, mode, pipe))
            }
        }
        Some("--open") => win32::manager::run(args.next().map(std::path::PathBuf::from)),
        Some(flag) if flag.starts_with("--") => {
            win32::native_ui::error(std::ptr::null_mut(), "Unknown desktop command.");
            false
        }
        _ => win32::manager::run(verb.map(std::path::PathBuf::from)),
    };
    if ok {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Rove Desktop targets Windows. Use the rove command line on other platforms.");
}
