use anyhow::{Result, ensure};
#[derive(Clone, Copy)]
pub struct Budget {
    pub mb: u64,
    pub workers: usize,
}
fn available_mb() -> u64 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::*;
        let mut info = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: the Windows API receives an initialized buffer of the documented size.
        if unsafe { GlobalMemoryStatusEx(&mut info) } != 0 {
            return info.ullAvailPhys >> 20;
        }
    }
    512
}
impl Budget {
    pub fn new(mb: u64, threads: usize, eco: bool) -> Result<Self> {
        let mb = mb.min(available_mb() / 2).min(if eco { 128 } else { 8192 });
        ensure!(mb >= 64, "At least 64 MiB of codec budget required");
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let workers = if eco {
            1
        } else {
            cores.min(if threads == 0 { 4 } else { threads }).min(32)
        };
        Ok(Self { mb, workers })
    }
    pub fn fit(self, per_worker_mb: u64) -> Result<usize> {
        let n = self.workers.min(((self.mb - 16) / per_worker_mb) as usize);
        ensure!(
            n > 0,
            "Codec needs at least {} MiB under this setting",
            per_worker_mb + 16
        );
        Ok(n)
    }
    pub fn dictionary(self, total: u64, level: u32) -> u32 {
        let target = 1u64 << [18, 20, 21, 22, 22, 23, 23, 24, 25, 26][level.min(9) as usize];
        let n = target.min(((self.mb - 32) << 20) / 14).min(
            total
                .max(65536)
                .checked_next_power_of_two()
                .unwrap_or(u64::MAX),
        );
        (1_u64 << n.ilog2()) as u32
    }
}
#[test]
fn budget() {
    let b = Budget {
        mb: 128,
        workers: 16,
    };
    assert_eq!(b.fit(48).unwrap(), 2);
    assert!(b.fit(124).is_err());
    assert!(b.dictionary(u64::MAX, 9) <= 8 << 20);
}
