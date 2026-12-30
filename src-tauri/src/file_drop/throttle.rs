use std::time::{Duration, Instant};

/// Simple per-transfer token-bucket bandwidth limiter.
/// Treats `max_mbps` as MiB/s (`mbps * 1024 * 1024` bytes/sec).
pub(super) struct BandwidthThrottle {
    limit_bps: u64,
    window_start: Instant,
    bytes_in_window: u64,
}

impl BandwidthThrottle {
    pub(super) fn from_mbps(max_mbps: Option<u32>) -> Self {
        let limit_bps = max_mbps
            .filter(|&m| m > 0)
            .map(|m| m as u64 * 1024 * 1024)
            .unwrap_or(0);
        Self {
            limit_bps,
            window_start: Instant::now(),
            bytes_in_window: 0,
        }
    }

    pub(super) async fn consume(&mut self, bytes: usize) {
        if self.limit_bps == 0 || bytes == 0 {
            return;
        }
        let elapsed = self.window_start.elapsed();
        if elapsed >= Duration::from_secs(1) {
            self.window_start = Instant::now();
            self.bytes_in_window = 0;
        }
        self.bytes_in_window = self.bytes_in_window.saturating_add(bytes as u64);
        let expected_secs = self.bytes_in_window as f64 / self.limit_bps as f64;
        let elapsed_secs = self.window_start.elapsed().as_secs_f64();
        if expected_secs > elapsed_secs {
            let sleep_secs = (expected_secs - elapsed_secs).min(2.0);
            tokio::time::sleep(Duration::from_secs_f64(sleep_secs)).await;
        }
    }
}
