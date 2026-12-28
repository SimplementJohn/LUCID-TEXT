use std::time::{Duration, Instant};

/// For a letter to come or to go.
const LETTER: Duration = Duration::from_millis(150);

/// Fast at first, soft at the end.
fn ease(since: Instant, lasts: Duration, now: Instant) -> f32 {
    let part = now.saturating_duration_since(since).as_secs_f32() / lasts.as_secs_f32();
    1. - (1. - part.clamp(0., 1.)).powi(3)
}

fn main() {
    let start = Instant::now();
    for step in 0..=5 {
        let now = start + Duration::from_millis(30 * step);
        println!("{:>3} ms: {:.2}", 30 * step, ease(start, LETTER, now));
    }
}
