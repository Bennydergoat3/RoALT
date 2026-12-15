use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use super::judge::{self, BLOCK_S, Guard, Seen, Win};
use super::{LAB_PLACE_ID, Limit, Outcome, Phase, Preset, Request, Status, Step, api};
use crate::App;
use crate::commands::now_ms;
use crate::error::{AppError, Result};
use crate::model::{AccountStatus, InstanceState, LaunchTarget};

const SETTLE: Duration = Duration::from_secs(20);
const JOIN_TIMEOUT: Duration = Duration::from_secs(180);
const SAMPLE: Duration = Duration::from_secs(2);
const BASELINE_SAMPLES: u32 = 10;
const MEASURE_BLOCKS: u32 = 2;
const HOLD_BLOCKS: u32 = 4;
const HOLD_TRIES: u32 = 3;
const MAX_CLIENTS: usize = 200;
const LIVE_LAG_MS: i64 = 75_000;
const LAST_KEY: &str = "bench_last";
const SECRET_KEY: &str = "bench_secret";

static STATUS: Mutex<Status> = Mutex::new(Status { running: false, phase: Phase::Idle, preset: None, clients: 0, planned: 0, error: None, last: None });
static STOP: AtomicBool = AtomicBool::new(false);

fn status() -> MutexGuard<'static, Status> {
    STATUS.lock().unwrap_or_else(|e| e.into_inner())
}

fn set(app: &AppHandle, f: impl FnOnce(&mut Status)) {
    f(&mut status());
    let _ = app.emit("bench://changed", ());
}

fn stopped() -> AppError {
    AppError::Invalid(tr!("The benchmark was stopped."))
}

fn unreachable_service(fail: api::Fail) -> AppError {
    match fail {
        api::Fail::Busy => AppError::Wait(tr!("Too many benchmarks from this network in the last hour. Try again later.")),
        _ => AppError::Wait(tr!("The benchmark service can't be reached. Run without uploading, or try again later.")),
    }
}

pub fn running() -> bool {
    status().running
}

pub fn last(s: &App) -> Option<Outcome> {
    s.db.setting_value(LAST_KEY).ok().flatten().and_then(|raw| serde_json::from_str(&raw).ok())
}

pub fn current(s: &App) -> Status {
    let mut st = status().clone();
    if st.last.is_none() {
        st.last = last(s);
    }
    st
}

pub fn stop() {
    STOP.store(true, Ordering::SeqCst);
}

pub async fn delete(app: &AppHandle) -> Result<()> {
    let s = app.state::<App>();
    let last = last(&s).ok_or_else(|| AppError::Invalid(tr!("There's no uploaded result to delete.")))?;
    if let (Some(run_id), Some(secret)) = (last.run_id.as_deref(), s.db.setting_value(SECRET_KEY)?) {
        api::delete(run_id, &secret).await.map_err(unreachable_service)?;
    }
    s.db.set_setting_value(LAST_KEY, None)?;
    s.db.set_setting_value(SECRET_KEY, None)?;
    set(app, |st| st.last = None);
    Ok(())
}

async fn pause(d: Duration) -> Result<()> {
    let mut left = d;
    while !left.is_zero() {
        if STOP.load(Ordering::SeqCst) {
            return Err(stopped());
        }
        let step = left.min(Duration::from_millis(500));
        tokio::time::sleep(step).await;
        left -= step;
    }
    Ok(())
}

fn pick_alts(eligible: Vec<i64>, picked: Option<&[i64]>) -> Vec<i64> {
    match picked {
        Some(picked) => picked.iter().copied().filter(|id| eligible.contains(id)).collect(),
        None => eligible,
    }
}

fn gates(s: &App, req: &Request) -> Result<Vec<i64>> {
    if LAB_PLACE_ID == 0 {
        return Err(AppError::Invalid(tr!("The benchmark isn't available yet.")));
    }
    if !s.db.settings()?.multi_instance {
        return Err(AppError::Invalid(tr!("Turn on multi-instance to launch several accounts.")));
    }
    if s.tracker.list().iter().any(|i| i.state != InstanceState::Exited) {
        return Err(AppError::Invalid(tr!("Close every Roblox client before a benchmark.")));
    }
    let main = s.db.main_account()?;
    if req.preset == Preset::M && main.is_none() {
        return Err(AppError::Invalid(tr!("Mark a MAIN first.")));
    }
    let eligible: Vec<i64> = s.db.accounts()?.into_iter().filter(|a| a.status != AccountStatus::Invalid && Some(a.id) != main).map(|a| a.id).collect();
    let alts = pick_alts(eligible, req.accounts.as_deref());
    let mut ids: Vec<i64> = main.filter(|_| req.preset == Preset::M).into_iter().chain(alts).collect();
    ids.truncate(req.max_clients.map_or(MAX_CLIENTS, |m| m as usize).clamp(2, MAX_CLIENTS));
    if ids.len() < 2 {
        return Err(AppError::Invalid(tr!("A benchmark needs at least two accounts that can sign in.")));
    }
    if !s.multi.is_active() {
        s.multi.enable()?;
    }
    Ok(ids)
}

pub async fn run(app: AppHandle, req: Request, started: tokio::sync::oneshot::Sender<Result<()>>) {
    let s = app.state::<App>();
    if status().running {
        let _ = started.send(Err(AppError::Invalid(tr!("A benchmark is already running."))));
        return;
    }
    let measuring = match s.bulk.begin_measuring() {
        Ok(m) => m,
        Err(e) => {
            let _ = started.send(Err(e));
            return;
        }
    };
    let accounts = match gates(&s, &req) {
        Ok(a) => a,
        Err(e) => {
            let _ = started.send(Err(e));
            return;
        }
    };
    STOP.store(false, Ordering::SeqCst);
    let planned = accounts.len() as u32;
    set(&app, |st| *st = Status { running: true, phase: Phase::Baseline, preset: Some(req.preset), clients: 0, planned, error: None, last: st.last.take() });
    let _ = started.send(Ok(()));
    log::info!("bench: {} run started with up to {planned} client(s), upload {}", req.preset.code(), req.upload);

    let mut bench = Bench { app: &app, s: &s, preset: req.preset, run: None, clients: Vec::new(), steps: Vec::new(), step_json: Vec::new() };
    let outcome = bench.drive(&req, &accounts).await;
    let run = bench.run.take();
    bench.close_all().await;
    super::clear_overlay();
    drop(measuring);

    match outcome {
        Ok(o) => {
            if let Ok(raw) = serde_json::to_string(&o) {
                let _ = s.db.set_setting_value(LAST_KEY, Some(&raw));
                let _ = s.db.set_setting_value(SECRET_KEY, run.as_ref().map(|r| r.run_secret.as_str()));
            }
            log::info!("bench: {} ended at N={} ({:?})", o.preset.code(), o.n, o.limit);
            set(&app, |st| {
                st.running = false;
                st.phase = Phase::Done;
                st.last = Some(o);
            });
        }
        Err(e) => {
            log::info!("bench: ended without a result: {e}");
            set(&app, |st| {
                st.running = false;
                st.phase = Phase::Idle;
                st.error = Some(e.to_string());
            });
        }
    }
}

struct Client {
    slot: u32,
    id: String,
    pid: u32,
    main: bool,
}

struct Block {
    passed: bool,
    guard: Option<Limit>,
    fps: f64,
    t0: i64,
    t1: i64,
    etw: BTreeMap<u32, f64>,
}

struct Bench<'a> {
    app: &'a AppHandle,
    s: &'a App,
    preset: Preset,
    run: Option<api::Started>,
    clients: Vec<Client>,
    steps: Vec<Step>,
    step_json: Vec<Value>,
}

impl Bench<'_> {
    async fn drive(&mut self, req: &Request, accounts: &[i64]) -> Result<Outcome> {
        let baseline = self.baseline().await?;
        let ac = crate::platform::on_ac_power().unwrap_or(true);
        if req.upload {
            self.run = Some(api::start(self.preset, accounts.len() as u32, LAB_PLACE_ID).await.map_err(unreachable_service)?);
        }
        let main_account = (self.preset == Preset::M).then(|| accounts[0]);
        super::set_overlay(LAB_PLACE_ID, self.preset, main_account);

        let mut first_fps: BTreeMap<u32, f64> = BTreeMap::new();
        let mut limit = Limit::Accounts;
        let mut over = false;
        for (slot, &account) in accounts.iter().enumerate() {
            let slot = slot as u32;
            set(self.app, |st| st.phase = Phase::Launching);
            match self.launch(account, slot, Some(account) == main_account).await? {
                Ok(c) => self.clients.push(c),
                Err(l) => {
                    limit = l;
                    over = true;
                    break;
                }
            }
            let n = self.clients.len() as u32;
            set(self.app, |st| {
                st.clients = n;
                st.phase = Phase::Settling;
            });
            pause(SETTLE).await?;
            set(self.app, |st| st.phase = Phase::Measuring);
            let measured = self.measure(MEASURE_BLOCKS).await?;
            self.record(n, &measured);
            if !measured.passed {
                limit = measured.guard.unwrap_or(Limit::Frames);
                over = true;
                self.close_newest().await;
                break;
            }
            first_fps.insert(n, measured.fps);
        }

        set(self.app, |st| st.phase = Phase::Holding);
        let mut hold: Option<Block> = None;
        for _ in 0..HOLD_TRIES {
            if self.clients.is_empty() {
                break;
            }
            let held = self.measure(HOLD_BLOCKS).await?;
            if held.passed {
                hold = Some(held);
                break;
            }
            self.close_newest().await;
        }
        let n = if hold.is_some() { self.clients.len() as u32 } else { 0 };
        set(self.app, |st| st.clients = n);
        let first = first_fps.get(&n).copied().unwrap_or(0.0);
        let end = hold.as_ref().map_or(0.0, |h| h.fps);
        let mut outcome = Outcome {
            preset: self.preset,
            n,
            more: !over,
            limit,
            steps: self.steps.clone(),
            stability: judge::stability(first, end),
            battery: !ac,
            uploaded: false,
            run_id: None,
            verdict: None,
            upload_error: None,
            at: now_ms(),
        };
        if let Some(run) = &self.run
            && !self.step_json.is_empty()
        {
            set(self.app, |st| st.phase = Phase::Uploading);
            let body = json!({
                "n": n,
                "more": outcome.more,
                "limit": limit,
                "steps": self.step_json,
                "hold": { "passed": hold.is_some(), "firstFps": first, "endFps": end },
                "ac": ac,
                "baselineCpuPct": baseline,
                "hardware": hardware(self.s),
            });
            outcome.run_id = Some(run.run_id.clone());
            match api::result(run, &body).await {
                Ok(v) => {
                    outcome.uploaded = true;
                    outcome.verdict = Some(v);
                }
                Err(e) => outcome.upload_error = Some(unreachable_service(e).to_string()),
            }
        }
        Ok(outcome)
    }

    async fn baseline(&self) -> Result<f64> {
        let mut sum = 0.0;
        let mut seen = 0u32;
        for _ in 0..BASELINE_SAMPLES {
            if let Some(cpu) = self.s.metrics.system().and_then(|u| u.cpu_pct) {
                sum += cpu;
                seen += 1;
            }
            pause(SAMPLE).await?;
        }
        Ok(if seen == 0 { 0.0 } else { sum / f64::from(seen) })
    }

    async fn launch(&self, account: i64, slot: u32, main: bool) -> Result<std::result::Result<Client, Limit>> {
        if crate::commands::no_room(self.s, account).is_some() {
            return Ok(Err(Limit::Ram));
        }
        let run = self.run.as_ref().map_or("local", |r| r.run_id.as_str());
        let target = LaunchTarget::Place { place_id: LAB_PLACE_ID, launch_data: Some(judge::launch_data(run, slot, self.preset, main)) };
        let launched = crate::commands::launch_tracked(self.app, self.s, account, target, None, None, true, None).await;
        let instance = match launched {
            Ok((_, i)) => i,
            Err(e) => {
                log::info!("bench: slot {slot} could not launch: {e}");
                return Ok(Err(Limit::Join));
            }
        };
        let client = Client { slot, id: instance.id.clone(), pid: instance.pid, main };
        let deadline = tokio::time::Instant::now() + JOIN_TIMEOUT;
        loop {
            match self.s.tracker.get(&instance.id).map(|i| i.state) {
                Some(InstanceState::InGame) => return Ok(Ok(client)),
                Some(InstanceState::Starting | InstanceState::Joining) if tokio::time::Instant::now() < deadline => pause(Duration::from_secs(1)).await?,
                state => {
                    log::info!("bench: slot {slot} did not join: {state:?}");
                    self.close(&client.id).await;
                    return Ok(Err(Limit::Join));
                }
            }
        }
    }

    async fn measure(&self, blocks: u32) -> Result<Block> {
        let mut strikes = 0u8;
        let mut passed = true;
        let mut fps = Vec::new();
        let mut etw = BTreeMap::new();
        let t0 = now_ms();
        let mut guard = Guard::default();
        for _ in 0..blocks {
            let block_start = now_ms();
            for _ in 0..(BLOCK_S as u64 / SAMPLE.as_secs()) {
                pause(SAMPLE).await?;
                let load = crate::instances::tuner::load(&self.s.metrics, true);
                let gpu = load.gpus.iter().map(|g| g.pct).fold(None, |m: Option<f64>, p| Some(m.map_or(p, |m| m.max(p))));
                let commit = crate::instances::metrics::pressure().map(|p| (p.commit_mb, p.limit_mb, p.avail_mb));
                if let Some(limit) = guard.sample(load.cpu_pct, gpu, commit) {
                    return Ok(Block { passed: false, guard: Some(limit), fps: 0.0, t0, t1: now_ms(), etw });
                }
            }
            let (ok, seen, block_etw) = self.judge_block(block_start).await;
            etw.extend(block_etw);
            if let Some(avg) = judge::avg_fps(&seen) {
                fps.push(avg);
            }
            strikes = if ok { 0 } else { strikes + 1 };
            if strikes >= judge::STRIKES_TO_FAIL {
                passed = false;
                break;
            }
        }
        let last = fps.last().copied().unwrap_or(0.0);
        Ok(Block { passed, guard: None, fps: last, t0, t1: now_ms(), etw })
    }

    async fn judge_block(&self, block_start: i64) -> (bool, Vec<Seen>, BTreeMap<u32, f64>) {
        let now = now_ms();
        let windows = match &self.run {
            Some(run) => api::live(run, block_start - BLOCK_S * 1000 - LIVE_LAG_MS).await.map(|l| l.windows).unwrap_or_default(),
            None => Vec::new(),
        };
        let mut all_ok = true;
        let mut seen = Vec::new();
        let mut etw_out = BTreeMap::new();
        for c in &self.clients {
            let parked = judge::parked(self.preset, c.main);
            let etw = crate::instances::frames::block(c.pid, 0, BLOCK_S).and_then(|b| judge::etw(b.frames, b.tail_ms));
            let game = judge::in_game(&recent(&windows, c.slot, now), parked);
            if let Some(e) = etw {
                etw_out.insert(c.slot, e.avg);
            }
            let ok = if self.run.is_none() && parked && etw.is_none() {
                self.s.tracker.get(&c.id).is_some_and(|i| i.state == InstanceState::InGame)
            } else {
                judge::client_ok(self.preset, c.main, etw, game)
            };
            all_ok &= ok;
            seen.extend(etw.or(game));
        }
        (all_ok, seen, etw_out)
    }

    fn record(&mut self, n: u32, b: &Block) {
        self.steps.push(Step { n, fps: b.fps, passed: b.passed });
        let etw: BTreeMap<String, f64> = b.etw.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        self.step_json.push(json!({ "n": n, "t0": b.t0, "t1": b.t1, "etw": etw }));
    }

    async fn close(&self, id: &str) {
        if let Err(e) = crate::commands::close_timed(self.app, id, |name| tr!("{name} was closed by the benchmark.", name = name), "bench").await {
            log::warn!("bench: could not close {id}: {e}");
        }
    }

    async fn close_newest(&mut self) {
        if let Some(c) = self.clients.pop() {
            self.close(&c.id).await;
        }
    }

    async fn close_all(&mut self) {
        while !self.clients.is_empty() {
            self.close_newest().await;
        }
    }
}

fn recent(windows: &[Win], slot: u32, now: i64) -> Vec<&Win> {
    let mine: Vec<&Win> = windows.iter().filter(|w| w.slot == slot).collect();
    let Some(newest) = mine.iter().map(|w| w.t1).max() else { return Vec::new() };
    if newest < now - LIVE_LAG_MS {
        return Vec::new();
    }
    mine.into_iter().filter(|w| w.t1 > newest - BLOCK_S * 1000).collect()
}

fn hardware(s: &App) -> Value {
    let system = s.metrics.system();
    let (gpu, vram_mb) = crate::instances::gpu::adapter().unwrap_or_else(|| (String::new(), 0.0));
    let os = crate::platform::os_version_line();
    let build = os.rsplit_once("build ").map(|(_, b)| b.trim_end_matches(')').to_owned()).unwrap_or_default();
    json!({
        "cpu": crate::platform::cpu_brand().trim(),
        "threads": crate::commands::cores(),
        "ramGb": system.map_or(0.0, |u| (u.mem_total_mb / 1024.0 * 10.0).round() / 10.0),
        "gpu": if gpu.is_empty() { "Unknown".to_owned() } else { gpu },
        "vramGb": (vram_mb / 1024.0 * 10.0).round() / 10.0,
        "integrated": crate::performance::integrated(vram_mb),
        "osBuild": if build.is_empty() { "unknown".to_owned() } else { build },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(slot: u32, t1: i64) -> Win {
        Win { slot, t0: t1 - 10_000, t1, frames: 100, heartbeat: 100, hist: vec![0; 48] }
    }

    #[test]
    fn picked_alts_keep_the_pick_order_and_drop_ineligible_ids() {
        assert_eq!(pick_alts(vec![1, 2, 3, 4], None), vec![1, 2, 3, 4]);
        assert_eq!(pick_alts(vec![1, 2, 3, 4], Some(&[4, 9, 2])), vec![4, 2]);
        assert!(pick_alts(vec![1, 2], Some(&[])).is_empty());
    }

    #[test]
    fn recent_keeps_the_last_thirty_seconds_of_a_slot() {
        let now = 1_000_000;
        let ws = vec![win(0, now - 60_000), win(0, now - 40_000), win(0, now - 30_000), win(0, now - 20_000), win(1, now - 10_000)];
        let got: Vec<i64> = recent(&ws, 0, now).iter().map(|w| w.t1).collect();
        assert_eq!(got, vec![now - 40_000, now - 30_000, now - 20_000]);
        assert!(recent(&ws, 2, now).is_empty());
        assert!(recent(&[win(0, now - LIVE_LAG_MS - 1)], 0, now).is_empty(), "stale windows mean the client stopped reporting");
    }
}
