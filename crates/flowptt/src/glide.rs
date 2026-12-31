use std::time::{Duration, Instant};

pub const GLIDE_TIME: Duration = Duration::from_millis(120);

#[derive(Default)]
pub struct Glide {
    under_way: Option<UnderWay>,
}

struct UnderWay {
    rows_behind: f64,
    since: Instant,
}

impl Glide {
    pub fn add(&mut self, rows: f64, now: Instant) {
        self.under_way = Some(UnderWay {
            rows_behind: self.rows_behind(now) + rows,
            since: now,
        });
    }

    pub fn stop(&mut self) {
        self.under_way = None;
    }

    pub fn is_over(&self, now: Instant) -> bool {
        self.under_way
            .as_ref()
            .is_none_or(|glide| now.duration_since(glide.since) >= GLIDE_TIME)
    }

    pub fn rows_behind(&self, now: Instant) -> f64 {
        self.under_way.as_ref().map_or(0.0, |glide| {
            let passed = now.duration_since(glide.since).as_secs_f64() / GLIDE_TIME.as_secs_f64();
            glide.rows_behind * (1.0 - passed.min(1.0)).powi(3)
        })
    }
}
