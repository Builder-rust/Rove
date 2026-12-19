use archive_core::{Action, Options, Progress, Report};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
    time::{Duration, Instant},
};

pub const MODES: &[&str] = &[
    "smart", "fastest", "fast", "normal", "maximum", "ultra", "eco", "custom",
];
pub fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn extension(path: &Path) -> Option<&'static str> {
    archive_core::Format::suffix(path, true).map(|(suffix, _)| suffix)
}
pub fn output_dir(path: &Path, quick: bool) -> Result<PathBuf, String> {
    let archive = archive_core::archive_path(path).map_err(|err| err.to_string())?;
    let path = archive.as_path();
    let file = name(path);
    let stem = extension(path).map_or(file.as_str(), |suffix| {
        &file[..file.len() - suffix.len() - 1]
    });
    let stem = stem
        .rsplit_once(".part")
        .filter(|(_, n)| {
            extension(path) == Some("rar") && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
        })
        .map_or(stem, |(base, _)| base);
    if stem.is_empty() || matches!(stem, "." | "..") || stem.ends_with(['.', ' ']) {
        return Err("Choose a new folder name for this archive.".into());
    }
    Ok(path.with_file_name(if quick && stem != file {
        stem.to_owned()
    } else {
        format!("{stem} extracted")
    }))
}
pub fn size(v: u64) -> String {
    let mut n = v as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
        if n < 1024. {
            return if unit == "B" {
                format!("{v} B")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1024.;
    }
    format!("{n:.1} PiB")
}
pub fn elapsed(s: f64) -> String {
    if s < 60. {
        format!("{s:.2} s")
    } else {
        format!("{}m {:02}s", s as u64 / 60, s as u64 % 60)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    Archive(Action),
    ExtractHere,
    Convert,
    EstimateZip(std::num::NonZeroU64),
}
impl From<Action> for Work {
    fn from(action: Action) -> Self {
        Self::Archive(action)
    }
}

pub enum Outcome {
    Prompt { incorrect: bool },
    Estimate(Result<archive_core::ZipEstimate, String>),
    Finished(Result<Report, String>),
}

pub struct Running {
    pub start: Instant,
    pub dest: PathBuf,
    cancel: Arc<AtomicBool>,
    latest: Arc<Mutex<Progress>>,
    result: Receiver<Outcome>,
}
pub struct Request {
    pub work: Work,
    pub inputs: Vec<PathBuf>,
    pub output: PathBuf,
    pub options: Options,
    pub verify: bool,
    pub volume_bytes: Option<std::num::NonZeroU64>,
    pub password_stdin: bool,
}
impl Request {
    fn process(mut self, cancel: &AtomicBool, notify: impl FnMut(&Progress)) -> Outcome {
        let Self {
            work,
            inputs,
            output,
            options,
            verify,
            volume_bytes,
            password_stdin,
        } = &mut self;
        if *password_stdin {
            match password_from_pipe() {
                Ok(password) => options.password = Some(password),
                Err(e) => return Outcome::Finished(Err(e)),
            }
        }
        if let Work::EstimateZip(target) = *work {
            return Outcome::Estimate(
                archive_core::estimate_zip_size(inputs, output, options, target, cancel, notify)
                    .map_err(|err| format!("{err:#}")),
            );
        }
        let result = match work {
            Work::ExtractHere => archive_core::extract_here(&inputs[0], options, cancel, notify),
            Work::Convert => archive_core::convert(&inputs[0], output, options, cancel, notify),
            Work::EstimateZip(_) => unreachable!("ZIP estimation is handled before archive work"),
            Work::Archive(Action::Create) => {
                if let Some(bytes) = *volume_bytes {
                    archive_core::create_volumes(
                        inputs, output, options, cancel, bytes, *verify, notify,
                    )
                } else {
                    archive_core::create(inputs, output, options, cancel, *verify, notify)
                }
            }
            Work::Archive(action) => {
                let dest = (*action == Action::Extract).then_some(output.as_path());
                archive_core::run(*action, inputs, dest, options, cancel, notify)
            }
        };
        match result {
            Err(err) => match archive_core::password_error(&err) {
                Some(kind) => Outcome::Prompt {
                    incorrect: kind == archive_core::PasswordError::Incorrect,
                },
                None => Outcome::Finished(Err(format!("{err:#}"))),
            },
            Ok(report) => Outcome::Finished(Ok(report)),
        }
    }
}

fn password_from_pipe() -> Result<String, String> {
    use windows_sys::Win32::{
        Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType},
        System::Console::{GetStdHandle, STD_INPUT_HANDLE},
    };
    // SAFETY: borrowed process input handle, never closed or retained.
    if unsafe { GetFileType(GetStdHandle(STD_INPUT_HANDLE)) } != FILE_TYPE_PIPE {
        return Err("A private input pipe is required.".into());
    }
    let mut bytes = String::new();
    std::io::stdin()
        .take(4099)
        .read_to_string(&mut bytes)
        .map_err(|_| "Could not read password")?;
    if bytes.ends_with('\n') {
        bytes.pop();
        if bytes.ends_with('\r') {
            bytes.pop();
        }
    }
    if bytes.is_empty() || bytes.len() > 4096 || bytes.contains(['\n', '\r', '\0']) {
        return Err("Expected one password line.".into());
    }
    Ok(bytes)
}

impl Running {
    pub fn begin(job: Request) -> Result<Self, String> {
        if job.inputs.is_empty() {
            return Err("Choose files first.".into());
        }
        let (tx, result) = sync_channel(1);
        let state = Self {
            start: Instant::now(),
            dest: if job.work == Work::ExtractHere {
                job.inputs[0].parent().unwrap_or(Path::new(".")).into()
            } else {
                job.output.clone()
            },
            cancel: Arc::default(),
            latest: Arc::default(),
            result,
        };
        let flag = state.cancel.clone();
        let latest = state.latest.clone();
        std::thread::Builder::new()
            .name("archive-worker".into())
            .spawn(move || {
                let mut last = None;
                let result = job.process(&flag, |p| {
                    if last.is_none_or(|t: Instant| t.elapsed() >= Duration::from_millis(75)) {
                        latest
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone_from(p);
                        last = Some(Instant::now());
                    }
                });
                let _ = tx.send(result);
            })
            .map_err(|e| e.to_string())?;
        Ok(state)
    }
    pub fn progress(&self) -> Progress {
        self.latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn cancelling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn take(&self) -> Option<Outcome> {
        match self.result.try_recv() {
            Ok(v) => Some(v),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Outcome::Finished(Err(
                "The archive worker stopped unexpectedly.".into(),
            ))),
        }
    }
}
