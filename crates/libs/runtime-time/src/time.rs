use std::time::Duration;
use web_time::Instant;

#[derive(Debug, Clone, Default)]
pub struct ActiveTimer {
    accumulated: Duration,
    active_since: Option<Instant>,
}

impl ActiveTimer {
    pub fn start_at(&mut self, now: Instant) {
        if self.active_since.is_none() {
            self.active_since = Some(now);
        }
    }

    pub fn pause_at(&mut self, now: Instant) -> u64 {
        if let Some(started_at) = self.active_since.take() {
            self.accumulated =
                self.accumulated.saturating_add(now.saturating_duration_since(started_at));
        }
        duration_millis(self.accumulated)
    }

    pub fn elapsed_ms_at(&self, now: Instant) -> u64 {
        let elapsed = self.active_since.map_or(self.accumulated, |started_at| {
            self.accumulated.saturating_add(now.saturating_duration_since(started_at))
        });
        duration_millis(elapsed)
    }

    pub fn reset(&mut self) {
        self.accumulated = Duration::ZERO;
        self.active_since = None;
    }
}

fn duration_millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub fn now_ms() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time error")
            .as_millis() as u64
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_time::SystemTime::now()
            .duration_since(web_time::SystemTime::UNIX_EPOCH)
            .expect("system time error")
            .as_millis() as u64
    }
}

pub fn unix_seconds() -> i64 {
    unix_ticks(1_000_000_000)
}

pub fn unix_millis() -> i64 {
    unix_ticks(1_000_000)
}

fn unix_ticks(nanos_per_tick: u128) -> i64 {
    match now().duration_since(web_time::UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_nanos() / nanos_per_tick).unwrap_or(i64::MAX),
        Err(error) => {
            let ticks = error.duration().as_nanos().div_ceil(nanos_per_tick);
            i64::try_from(-(ticks as i128)).unwrap_or(i64::MIN)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn now() -> std::time::SystemTime {
    std::time::SystemTime::now()
}

#[cfg(target_arch = "wasm32")]
pub fn now() -> web_time::SystemTime {
    web_time::SystemTime::now()
}

#[cfg(test)]
#[path = "time_tests.rs"]
mod time_tests;
