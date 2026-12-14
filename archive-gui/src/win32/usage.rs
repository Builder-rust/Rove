use std::time::{Duration, Instant};
use crate::win32::raw::*;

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
        let now = Instant::now();
        if self
            .last
            .is_some_and(|(t, _)| t.elapsed() < Duration::from_millis(450))
        {
            return;
        }
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let mut times = [FILETIME::default(); 4];
        // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no close.
        // All output buffers are distinct, fully sized, and live through the call.
        unsafe {
            let handle = GetCurrentProcess();
            self.memory = (K32GetProcessMemoryInfo(handle, &mut counters, counters.cb) != 0)
                .then_some(counters.WorkingSetSize);
            let [created, exited, kernel, user] = &mut times;
            if GetProcessTimes(handle, created, exited, kernel, user) == 0 {
                self.cpu = None;
                return;
            }
            let ticks = |t: &FILETIME| ((t.dwHighDateTime as u64) << 32) | u64::from(t.dwLowDateTime);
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
