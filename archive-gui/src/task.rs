use archive_core::{Action, Options, Progress, Report};

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, TryRecvError, sync_channel},
    },
    time::{Duration, Instant},
};

pub struct Running {
    pub action: Action,
    pub start: Instant,
    cancel: Arc<AtomicBool>,
    // Replace the sample in place. The UI cannot accumulate pending progress events.
    latest: Arc<Mutex<Progress>>,
    result: Receiver<Result<Report, String>>,
}
impl Running {
    pub fn begin(
        ctx: &egui::Context,
        action: Action,
        inputs: Vec<PathBuf>,
        output: Option<PathBuf>,
        options: Options,
    ) -> Result<Self, String> {
        let (tx, result) = sync_channel(1);
        let running = Self {
            action,
            start: Instant::now(),
            cancel: Arc::default(),
            latest: Arc::default(),
            result,
        };
        let cancel = running.cancel.clone();
        let latest = running.latest.clone();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("archive-worker".into())
            .spawn(move || {
                let mut last = None;
                let result =
                    archive_core::run(action, &inputs, output.as_deref(), &options, &cancel, |p| {
                        if last.is_none_or(|instant: Instant| {
                            instant.elapsed() >= Duration::from_millis(80)
                        }) {
                            latest.lock().unwrap().clone_from(p);
                            last = Some(Instant::now());
                            ctx.request_repaint();
                        }
                    })
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send(result);
                ctx.request_repaint();
            })
            .map_err(|e| e.to_string())?;
        Ok(running)
    }
    pub fn take(&self) -> Option<Result<Report, String>> {
        match self.result.try_recv() {
            Ok(v) => Some(v),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err("The archive worker exited unexpectedly.".into()))
            }
        }
    }
    pub fn progress(&self) -> Progress {
        self.latest.lock().unwrap().clone()
    }
    pub fn cancelling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Usage {
    #[cfg(windows)]
    last: Option<(Instant, u64)>,
    pub memory: Option<usize>,
    pub cpu: Option<f64>,
}

impl Usage {
    #[cfg(not(windows))]
    pub fn sample(&mut self) {}
    #[cfg(windows)]
    pub fn sample(&mut self) {
        use windows_sys::Win32::{
            Foundation::FILETIME,
            System::{
                ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
                Threading::{GetCurrentProcess, GetProcessTimes},
            },
        };
        let now = Instant::now();
        if self
            .last
            .is_some_and(|(t, _)| t.elapsed() < Duration::from_millis(450))
        {
            return;
        }
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let mut times = [FILETIME::default(); 4];
        // SAFETY: the current process pseudo-handle needs no close. All output
        // buffers are distinct, fully sized, and live through these calls.
        unsafe {
            let handle = GetCurrentProcess();
            self.memory = (K32GetProcessMemoryInfo(handle, &mut counters, counters.cb) != 0)
                .then_some(counters.WorkingSetSize);
            let [created, exited, kernel, user] = &mut times;
            if GetProcessTimes(handle, created, exited, kernel, user) == 0 {
                self.cpu = None;
                return;
            }
            let ticks =
                |t: &FILETIME| ((t.dwHighDateTime as u64) << 32) | u64::from(t.dwLowDateTime);
            let total = ticks(kernel) + ticks(user);
            if let Some((t, previous)) = self.last {
                let cores = std::thread::available_parallelism().map_or(1, usize::from);
                self.cpu = Some(
                    total.saturating_sub(previous) as f64
                        / 100_000.0
                        / (now - t).as_secs_f64()
                        / cores as f64,
                );
            }
            self.last = Some((now, total));
        }
    }
}
