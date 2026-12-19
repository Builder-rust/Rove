//! Explicit local consent and a 14-day update-check schedule.
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const INTERVAL: u64 = 14 * 24 * 60 * 60;
const MAX_RECORD: u64 = 128;
static NONCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct State {
    enabled: bool,
    last_attempt: u64,
}

impl State {
    fn due(self, now: u64) -> bool {
        self.enabled
            && now
                .checked_sub(self.last_attempt)
                .is_some_and(|n| n >= INTERVAL)
    }

    fn parse(record: &str) -> Result<Self, String> {
        let mut lines = record.lines();
        let enabled = match lines.next() {
            Some("enabled=0") => false,
            Some("enabled=1") => true,
            _ => return Err("Invalid Rove update preferences.".into()),
        };
        let last_attempt = lines
            .next()
            .and_then(|line| line.strip_prefix("last_attempt="))
            .filter(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|number| number.parse::<u64>().ok())
            .ok_or_else(|| "Invalid Rove update preferences.".to_string())?;
        if lines.next().is_some() || (enabled && last_attempt == 0) {
            return Err("Invalid Rove update preferences.".into());
        }
        Ok(Self {
            enabled,
            last_attempt,
        })
    }
}

pub(super) struct Preferences {
    path: PathBuf,
    state: State,
}

impl Preferences {
    pub(super) fn load() -> Result<Self, String> {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(|| "Windows user storage is unavailable.".to_string())?;
        Self::load_at(base.join("Rove").join("update-preferences-v1"))
    }

    fn load_at(path: PathBuf) -> Result<Self, String> {
        Ok(Self {
            state: read_state(&path)?,
            path,
        })
    }

    pub(super) fn enabled(&self) -> bool {
        self.state.enabled
    }

    pub(super) fn due(&self) -> bool {
        now().is_ok_and(|n| self.state.due(n))
    }

    pub(super) fn set_enabled(&mut self, enabled: bool) -> Result<(), String> {
        let time = if enabled { now()? } else { 0 };
        self.mutate(|state| {
            if state.enabled == enabled {
                return (state, false);
            }
            (
                State {
                    enabled,
                    last_attempt: time,
                },
                true,
            )
        })?;
        Ok(())
    }

    pub(super) fn record_attempt(&mut self) -> Result<(), String> {
        if !self.state.enabled {
            return Ok(());
        }
        let time = now()?;
        self.mutate(|state| {
            if !state.enabled || time < state.last_attempt {
                return (state, false);
            }
            (
                State {
                    last_attempt: time,
                    ..state
                },
                true,
            )
        })?;
        Ok(())
    }

    pub(super) fn claim_due(&mut self) -> Result<bool, String> {
        self.claim_at(now()?)
    }

    fn claim_at(&mut self, time: u64) -> Result<bool, String> {
        if !self.state.due(time) {
            return Ok(false);
        }
        self.mutate(|state| {
            if !state.due(time) {
                return (state, false);
            }
            (
                State {
                    last_attempt: time,
                    ..state
                },
                true,
            )
        })
    }

    /// Serialize writers and automatic claims across simultaneously open managers.
    fn mutate(&mut self, f: impl FnOnce(State) -> (State, bool)) -> Result<bool, String> {
        let parent = self.path.parent().ok_or_else(storage_error)?;
        fs::create_dir_all(parent).map_err(|_| storage_error())?;
        let lock_path = self.path.with_extension("lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_path)
            .map_err(|_| storage_error())?;
        lock.try_lock()
            .map_err(|_| "Rove update preferences are busy. Try again shortly.".to_string())?;
        let disk = read_state(&self.path)?;
        let (next, write) = f(disk);
        if write {
            save_state(&self.path, next)?;
        }
        self.state = next;
        Ok(write)
    }
}

fn now() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| "System clock is unavailable.".to_string())
}

fn storage_error() -> String {
    "Could not access Rove update preferences.".into()
}

fn read_state(path: &Path) -> Result<State, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(State::default()),
        Err(_) => return Err(storage_error()),
    };
    if !meta.file_type().is_file() || meta.len() > MAX_RECORD {
        return Err("Invalid Rove update preferences.".into());
    }
    let mut record = String::new();
    fs::File::open(path)
        .map_err(|_| storage_error())?
        .take(MAX_RECORD + 1)
        .read_to_string(&mut record)
        .map_err(|_| storage_error())?;
    if record.len() as u64 > MAX_RECORD {
        return Err("Invalid Rove update preferences.".into());
    }
    State::parse(&record)
}

fn save_state(path: &Path, state: State) -> Result<(), String> {
    let suffix = NONCE.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_extension(format!("{}.{}.{}.tmp", std::process::id(), now()?, suffix));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|_| storage_error())?;
    let result = (|| -> std::io::Result<()> {
        let mut file = file;
        writeln!(file, "enabled={}", u8::from(state.enabled))?;
        writeln!(file, "last_attempt={}", state.last_attempt)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|_| storage_error())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadence_requires_consent_and_waits_fourteen_full_days() {
        assert!(!State::default().due(u64::MAX));
        let state = State {
            enabled: true,
            last_attempt: 10,
        };
        assert!(!state.due(9));
        assert!(!state.due(10 + INTERVAL - 1));
        assert!(state.due(10 + INTERVAL));
    }

    #[test]
    fn malformed_or_unversioned_records_never_grant_consent() {
        for bad in [
            "enabled=1",
            "enabled=1\nlast_attempt=0",
            "enabled=1\nlast_attempt=2\nenabled=0",
            "enabled=yes\nlast_attempt=2",
            "enabled=1\nlast_attempt=-1",
        ] {
            assert!(State::parse(bad).is_err());
        }
    }

    #[test]
    fn repeated_open_claims_once_and_off_never_writes_an_attempt() -> Result<(), String> {
        let id = NONCE.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rove-update-prefs-{}-{}-{id}",
            std::process::id(),
            now()?
        ));
        let path = dir.join("preferences");
        let mut first = Preferences::load_at(path.clone())?;
        first.record_attempt()?;
        assert!(!path.exists());
        fs::create_dir(&dir).map_err(|_| storage_error())?;
        save_state(
            &path,
            State {
                enabled: true,
                last_attempt: 10,
            },
        )?;
        let mut first = Preferences::load_at(path.clone())?;
        let mut other = Preferences::load_at(path.clone())?;
        let time = 10 + INTERVAL;
        assert!(first.claim_at(time)?);
        assert!(!other.claim_at(time)?);
        assert!(other.enabled());
        first.set_enabled(false)?;
        assert!(!Preferences::load_at(path.clone())?.enabled());
        fs::remove_file(&path).map_err(|_| storage_error())?;
        fs::remove_file(path.with_extension("lock")).map_err(|_| storage_error())?;
        fs::remove_dir(dir).map_err(|_| storage_error())?;
        Ok(())
    }
}
