use super::{Limit, Preset};

pub const BLOCK_S: i64 = 30;
pub const STRIKES_TO_FAIL: u8 = 2;
pub const HOT_PCT: f64 = 95.0;
pub const HOT_SAMPLES: u32 = 10;
pub const COMMIT_MAX: f64 = 0.90;
pub const AVAIL_MIN_MB: u64 = 1536;

const BUCKETS: usize = 48;
const MAX_MS: f64 = 2000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub avg: f64,
    pub low: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub avg: f64,
    pub low: f64,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Win {
    pub slot: u32,
    pub t0: i64,
    pub t1: i64,
    pub frames: u32,
    pub heartbeat: u32,
    pub hist: Vec<u32>,
}

pub fn parked(preset: Preset, main: bool) -> bool {
    preset == Preset::P || (preset == Preset::M && !main)
}

pub fn target(preset: Preset, main: bool) -> Target {
    match preset {
        _ if parked(preset, main) => Target { avg: 9.0, low: 4.0 },
        Preset::W => Target { avg: 13.5, low: 7.5 },
        Preset::A => Target { avg: 27.0, low: 20.0 },
        _ => Target { avg: 54.0, low: 40.0 },
    }
}

fn bucket_center(index: usize) -> f64 {
    if index + 1 >= BUCKETS {
        return MAX_MS;
    }
    let lower = |i: usize| MAX_MS.powf(i as f64 / (BUCKETS - 1) as f64);
    (lower(index) * lower(index + 1)).sqrt()
}

pub fn percentile_ms(hist: &[u32], q: f64) -> Option<f64> {
    let total: u64 = hist.iter().map(|&c| u64::from(c)).sum();
    if total == 0 {
        return None;
    }
    let want = (total as f64 * q).ceil().max(1.0) as u64;
    let mut seen = 0u64;
    for (i, &c) in hist.iter().enumerate() {
        seen += u64::from(c);
        if seen >= want {
            return Some(bucket_center(i));
        }
    }
    Some(MAX_MS)
}

pub fn in_game(wins: &[&Win], parked: bool) -> Option<Seen> {
    let ms: i64 = wins.iter().map(|w| w.t1 - w.t0).sum();
    if ms <= 0 {
        return None;
    }
    let count: u64 = wins.iter().map(|w| u64::from(if parked { w.heartbeat } else { w.frames })).sum();
    let mut hist = vec![0u32; BUCKETS];
    for w in wins {
        for (slot, &c) in hist.iter_mut().zip(&w.hist) {
            *slot = slot.saturating_add(c);
        }
    }
    let p99 = percentile_ms(&hist, 0.99)?;
    Some(Seen { avg: count as f64 * 1000.0 / ms as f64, low: 1000.0 / p99 })
}

pub fn etw(frames: u32, tail_ms: f64) -> Option<Seen> {
    (frames > 0 && tail_ms > 0.0).then(|| Seen { avg: f64::from(frames) / BLOCK_S as f64, low: 1000.0 / tail_ms })
}

pub fn client_ok(preset: Preset, main: bool, etw: Option<Seen>, game: Option<Seen>) -> bool {
    let t = target(preset, main);
    let meets = |s: Seen| s.avg >= t.avg && s.low >= t.low;
    if parked(preset, main) {
        return game.is_some_and(meets) && etw.is_none_or(|e| e.avg >= t.avg);
    }
    etw.or(game).is_some_and(meets)
}

pub fn avg_fps(seen: &[Seen]) -> Option<f64> {
    (!seen.is_empty()).then(|| seen.iter().map(|s| s.avg).sum::<f64>() / seen.len() as f64)
}

#[derive(Default, Debug)]
pub struct Guard {
    cpu_hot: u32,
    gpu_hot: u32,
}

impl Guard {
    pub fn sample(&mut self, cpu_pct: Option<f64>, gpu_pct: Option<f64>, commit: Option<(u64, u64, u64)>) -> Option<Limit> {
        if let Some((commit_mb, limit_mb, avail_mb)) = commit
            && limit_mb > 0
            && (commit_mb as f64 > limit_mb as f64 * COMMIT_MAX || avail_mb < AVAIL_MIN_MB)
        {
            return Some(Limit::Ram);
        }
        let streak = |hot: &mut u32, pct: Option<f64>| {
            *hot = if pct.is_some_and(|p| p >= HOT_PCT) { *hot + 1 } else { 0 };
            *hot >= HOT_SAMPLES
        };
        if streak(&mut self.cpu_hot, cpu_pct) {
            return Some(Limit::Cpu);
        }
        streak(&mut self.gpu_hot, gpu_pct).then_some(Limit::Gpu)
    }
}

pub fn stability(first_fps: f64, end_fps: f64) -> Option<u32> {
    (first_fps > 0.0 && end_fps >= 0.0).then(|| (end_fps / first_fps * 1000.0).floor() as u32)
}

pub fn launch_data(run: &str, slot: u32, preset: Preset, main: bool) -> String {
    format!(r#"{{"v":1,"r":"{run}","k":{slot},"p":"{}","m":{}}}"#, preset.code(), u8::from(main))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(slot: u32, frames: u32, heartbeat: u32, at_ms: f64) -> Win {
        let mut hist = vec![0; BUCKETS];
        let i = ((at_ms.ln() / MAX_MS.ln()) * (BUCKETS - 1) as f64).floor() as usize;
        hist[i] = frames.max(heartbeat);
        Win { slot, t0: 0, t1: 10_000, frames, heartbeat, hist }
    }

    #[test]
    fn targets_follow_the_preset_table() {
        assert_eq!(target(Preset::P, false), Target { avg: 9.0, low: 4.0 });
        assert_eq!(target(Preset::W, false), Target { avg: 13.5, low: 7.5 });
        assert_eq!(target(Preset::A, false), Target { avg: 27.0, low: 20.0 });
        assert_eq!(target(Preset::M, true), Target { avg: 54.0, low: 40.0 });
        assert_eq!(target(Preset::M, false), target(Preset::P, false));
    }

    #[test]
    fn percentiles_read_bucket_centers() {
        assert_eq!(percentile_ms(&[0; BUCKETS], 0.99), None);
        let mut hist = vec![0; BUCKETS];
        hist[47] = 1;
        assert_eq!(percentile_ms(&hist, 0.99), Some(MAX_MS));
        let w = win(0, 300, 300, 33.0);
        let p = percentile_ms(&w.hist, 0.99).unwrap();
        assert!((28.0..40.0).contains(&p), "{p}");
    }

    #[test]
    fn parked_is_judged_in_game_and_etw_only_when_present() {
        let ok = win(0, 0, 100, 100.0);
        let game = in_game(&[&ok], true);
        assert!(client_ok(Preset::P, false, None, game));
        assert!(!client_ok(Preset::P, false, etw(150, 200.0), game), "ETW says 5 FPS");
        assert!(!client_ok(Preset::P, false, None, None), "no windows fails");
        let slow = win(0, 0, 60, 100.0);
        assert!(!client_ok(Preset::P, false, None, in_game(&[&slow], true)), "6/s heartbeat");
        let gappy = win(0, 0, 100, 400.0);
        assert!(!client_ok(Preset::P, false, None, in_game(&[&gappy], true)), "p99 gap over 250 ms");
    }

    #[test]
    fn shown_presets_prefer_etw_and_fall_back_to_in_game() {
        let w = win(0, 300, 300, 33.0);
        assert!(client_ok(Preset::A, false, None, in_game(&[&w], false)));
        assert!(!client_ok(Preset::A, false, etw(600, 80.0), in_game(&[&w], false)), "ETW low of 12.5 wins");
        assert!(client_ok(Preset::W, false, etw(450, 100.0), None));
        assert!(!client_ok(Preset::M, true, etw(900, 30.0), None), "MAIN at 30 FPS");
    }

    #[test]
    fn guards_need_twenty_hot_seconds_and_ram_trips_at_once() {
        let mut g = Guard::default();
        for _ in 0..HOT_SAMPLES - 1 {
            assert_eq!(g.sample(Some(99.0), None, None), None);
        }
        assert_eq!(g.sample(Some(99.0), None, None), Some(Limit::Cpu));
        let mut g = Guard::default();
        for _ in 0..HOT_SAMPLES - 1 {
            g.sample(None, Some(97.0), None);
        }
        assert_eq!(g.sample(Some(50.0), Some(50.0), None), None, "a cool sample resets");
        assert_eq!(Guard::default().sample(None, None, Some((95, 100, 4000))), Some(Limit::Ram));
        assert_eq!(Guard::default().sample(None, None, Some((50, 100, 1000))), Some(Limit::Ram));
        assert_eq!(Guard::default().sample(None, None, Some((50, 100, 4000))), None);
    }

    #[test]
    fn stability_and_launch_data() {
        assert_eq!(stability(10.0, 9.9), Some(990));
        assert_eq!(stability(0.0, 9.9), None);
        assert_eq!(launch_data("abcdefghabcdefgh", 3, Preset::W, false), r#"{"v":1,"r":"abcdefghabcdefgh","k":3,"p":"W","m":0}"#);
        assert!(launch_data("local", 199, Preset::M, true).len() <= 80);
    }
}
