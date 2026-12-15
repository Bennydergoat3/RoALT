use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{AppError, Result};
use crate::model::{Adaptive, Gpu, Limits, MemThrottle, Msaa, RenderFlags, Settings, SettingsPatch, TextureQuality, WindowLayout};

const FORMAT: &str = "roalt-performance";
const VERSION: u32 = 1;
pub const MAX_BYTES: usize = 64 * 1024;
const PREVIEW_FPS: [u32; 6] = [0, 1, 5, 15, 30, 60];
const SETTINGS_CODE: &str = "LAB1-";

#[derive(Serialize, Deserialize, TS, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Profile {
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps_cap: Option<u32>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_graphics: Option<bool>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lighter_rendering: Option<bool>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub render_flags: Option<RenderFlags>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimize_on_launch: Option<bool>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mute_on_launch: Option<bool>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub micro_width: Option<u32>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub micro_height: Option<u32>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiny_on_launch: Option<bool>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem_restart_mb: Option<u32>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem_throttle: Option<MemThrottle>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_every_min: Option<u32>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_spread: Option<bool>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fair_cap: Option<bool>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adaptive: Option<Adaptive>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<Gpu>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_fps: Option<u32>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    format: String,
    version: u32,
    #[serde(default)]
    exported_at: i64,
    #[serde(default)]
    settings: Profile,
}

fn not_a_profile() -> AppError {
    AppError::Invalid(tr!("This isn't a RoALT performance profile."))
}

pub fn of(v: &Settings, preview_fps: Option<u32>, now_ms: i64) -> String {
    let settings = Profile {
        fps_cap: Some(v.fps_cap),
        low_graphics: Some(v.low_graphics),
        lighter_rendering: Some(v.lighter_rendering),
        render_flags: Some(v.render_flags),
        minimize_on_launch: Some(v.minimize_on_launch),
        mute_on_launch: Some(v.mute_on_launch),
        micro_width: Some(v.micro_width),
        micro_height: Some(v.micro_height),
        tiny_on_launch: Some(v.tiny_on_launch),
        mem_restart_mb: Some(v.mem_restart_mb),
        mem_throttle: Some(v.mem_throttle),
        trim_every_min: Some(v.trim_every_min),
        auto_spread: Some(v.auto_spread),
        fair_cap: Some(v.fair_cap),
        adaptive: Some(without_cores(v.adaptive)),
        gpu: Some(v.gpu),
        preview_fps: preview_fps.filter(|f| PREVIEW_FPS.contains(f)),
    };
    let file = File { format: FORMAT.into(), version: VERSION, exported_at: now_ms, settings };
    serde_json::to_string_pretty(&file).expect("plain data serializes")
}

fn without_cores(mut a: Adaptive) -> Adaptive {
    a.background.affinity = None;
    a
}

pub(crate) fn patch_of(p: &Profile) -> SettingsPatch {
    SettingsPatch {
        fps_cap: p.fps_cap,
        low_graphics: p.low_graphics,
        lighter_rendering: p.lighter_rendering,
        render_flags: p.render_flags,
        minimize_on_launch: p.minimize_on_launch,
        mute_on_launch: p.mute_on_launch,
        micro_width: p.micro_width,
        micro_height: p.micro_height,
        tiny_on_launch: p.tiny_on_launch,
        mem_restart_mb: p.mem_restart_mb,
        mem_throttle: p.mem_throttle,
        trim_every_min: p.trim_every_min,
        auto_spread: p.auto_spread,
        fair_cap: p.fair_cap,
        adaptive: p.adaptive,
        gpu: p.gpu,
        ..Default::default()
    }
}

pub fn per_client(p: Profile) -> Profile {
    Profile { mem_throttle: None, trim_every_min: None, auto_spread: None, fair_cap: None, preview_fps: None, ..p }
}

pub fn overlay<'a>(v: &'a Settings, p: Option<&Profile>) -> std::borrow::Cow<'a, Settings> {
    let Some(p) = p else { return std::borrow::Cow::Borrowed(v) };
    let mut v = v.clone();
    macro_rules! over {
        ($($f:ident),*) => { $(if let Some(x) = p.$f { v.$f = x; })* };
    }
    over!(fps_cap, low_graphics, lighter_rendering, render_flags, minimize_on_launch, mute_on_launch, micro_width, micro_height, tiny_on_launch, mem_restart_mb, adaptive, gpu);
    std::borrow::Cow::Owned(v)
}

pub fn layered<'a>(v: &'a Settings, rule: Option<&Profile>, own: Option<&Profile>) -> std::borrow::Cow<'a, Settings> {
    match overlay(v, rule) {
        std::borrow::Cow::Borrowed(v) => overlay(v, own),
        std::borrow::Cow::Owned(r) => std::borrow::Cow::Owned(overlay(&r, own).into_owned()),
    }
}

fn file_of(text: &str) -> Result<File> {
    let Some(code) = text.trim().strip_prefix(SETTINGS_CODE) else {
        return serde_json::from_str(text).map_err(|_| not_a_profile());
    };
    let json = URL_SAFE_NO_PAD.decode(code).ok().filter(|j| j.first() == Some(&b'{')).ok_or_else(not_a_profile)?;
    let settings = serde_json::from_slice(&json).map_err(|_| not_a_profile())?;
    Ok(File { format: FORMAT.into(), version: VERSION, exported_at: 0, settings })
}

pub fn parse(text: &str, current: &Settings) -> Result<Profile> {
    if text.len() > MAX_BYTES {
        return Err(not_a_profile());
    }
    let file = file_of(text.trim_start_matches('\u{feff}'))?;
    if file.format != FORMAT {
        return Err(not_a_profile());
    }
    if file.version > VERSION {
        return Err(AppError::Invalid(tr!("This profile was made by a newer RoALT; update RoALT first.")));
    }
    let mut p = file.settings;
    p.adaptive = p.adaptive.map(without_cores);
    check(&p, current)?;
    p.preview_fps = p.preview_fps.filter(|f| PREVIEW_FPS.contains(f));
    Ok(p)
}

fn applied(p: &Profile, current: &Settings) -> Result<Settings> {
    let mut v = current.clone();
    crate::commands::apply_performance(&mut v, &patch_of(p))?;
    if let Some(m) = p.mute_on_launch {
        v.mute_on_launch = m;
    }
    Ok(v)
}

pub fn check(p: &Profile, current: &Settings) -> Result<()> {
    applied(p, current).map(drop)
}

const LIGHT_BELOW: f64 = 0.60;
const TIGHT_BELOW: f64 = 0.85;
const FPS_STEPS: [u32; 4] = [60, 30, 20, 10];
const GPU_BUSY: f64 = 80.0;
const GPU_LOW_GRAPHICS: f64 = 50.0;
const MINIMIZE_FROM: u32 = 4;
const MUTE_FROM: u32 = 3;
const TINY: (u32, u32) = (240, 180);
const BG_CAP: (u8, u8) = (25, 10);
const THROTTLE_CAP: u8 = 10;
const THROTTLE_X: f64 = 1.5;
const RESTART_X: f64 = 2.0;
const RESTART_MIN_MB: f64 = 2048.0;
const THROTTLE_UNDER_RESTART: f64 = 0.75;
pub const LONG_RUN_MS: i64 = 2 * 3_600_000;
const LONG_CRASHES: u32 = 2;

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Tier {
    Light,
    Tight,
    Over,
}

#[derive(Serialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Caps {
    Works,
    Refused,
    #[default]
    Unknown,
}

#[derive(Serialize, TS, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Bench {
    pub cores: u32,
    pub ram_mb: f64,
    pub clients: u32,
    pub background: u32,
    pub per_mb: f64,
    pub peak_private_mb: f64,
    pub per_cores: f64,
    pub free_cores: f64,
    pub under_limits: bool,
    pub other_mb: f64,
    pub other_cores: f64,
    pub gpu_peak: Option<f64>,
    pub caps: Caps,
    pub mem_restarts: u32,
    pub long_crashes: u32,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SuggestionId {
    FpsCap,
    LowGraphics,
    LighterRendering,
    MinimizeOnLaunch,
    TinyOnLaunch,
    MuteOnLaunch,
    AutoSpread,
    FairCap,
    Adaptive,
    TrimEveryMin,
    MemThrottle,
    MemRestart,
    PreviewFps,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Suggestion {
    pub id: SuggestionId,
    pub params: std::collections::BTreeMap<String, f64>,
    pub profile: Profile,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Advice {
    pub n: u32,
    pub tier: Tier,
    pub ram_ratio: f64,
    pub cpu_ratio: f64,
    pub room: Option<u32>,
    pub suggestions: Vec<Suggestion>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Benchmark {
    pub bench: Bench,
    pub advice: Advice,
    pub saved: Option<String>,
}

pub struct Round {
    pub games: Vec<(crate::model::ClientMetrics, bool)>,
    pub clients_mb: f64,
    pub clients_cpu: f64,
    pub system: crate::model::SystemUsage,
}

pub fn measured(rounds: &[Round], cores: u32) -> Bench {
    let cores = cores.max(1);
    let mean = |v: Vec<f64>| if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 };
    let games = || rounds.iter().flat_map(|r| &r.games);
    let background: Vec<f64> = games().filter(|g| g.1).filter_map(|g| g.0.cpu_pct).collect();
    let free = if background.is_empty() { 0.0 } else { mean(rounds.iter().map(|r| r.games.iter().filter(|g| !g.1).filter_map(|g| g.0.cpu_pct).sum()).collect()) };
    let cpu = if background.is_empty() { games().filter_map(|g| g.0.cpu_pct).collect() } else { background };
    let last = rounds.last();
    Bench {
        cores,
        ram_mb: last.map_or(0.0, |r| r.system.mem_total_mb),
        clients: last.map_or(0, |r| r.games.len() as u32),
        background: last.map_or(0, |r| r.games.iter().filter(|g| g.1).count() as u32),
        per_mb: mean(games().map(|g| g.0.memory_mb).collect()),
        peak_private_mb: games().map(|g| g.0.private_mb).fold(0.0, f64::max),
        per_cores: mean(cpu) * f64::from(cores) / 100.0,
        free_cores: free * f64::from(cores) / 100.0,
        other_mb: mean(rounds.iter().map(|r| (r.system.mem_used_mb - r.clients_mb).max(0.0)).collect()),
        other_cores: mean(rounds.iter().filter_map(|r| r.system.cpu_pct.map(|c| (c - r.clients_cpu).max(0.0))).collect()) * f64::from(cores) / 100.0,
        gpu_peak: rounds
            .iter()
            .filter_map(|r| r.games.iter().filter_map(|g| g.0.gpu_pct).reduce(|a, b| a + b))
            .reduce(f64::max)
            .map(|g| g.min(100.0)),
        ..Bench::default()
    }
}

fn fit(all: f64, other: f64, per: f64, fixed: u32) -> u32 {
    (((TIGHT_BELOW * all - other) / per).floor() + f64::from(fixed)).max(0.0) as u32
}

const PER_CLIENT_MAX_ALTS: (f64, f64) = (600.0, 0.10);
const PER_CLIENT_BALANCED: (f64, f64) = (900.0, 0.30);
const PER_CLIENT_DEFAULTS: (f64, f64) = (1400.0, 0.90);
const INTEGRATED_BELOW_MB: f64 = 512.0;

/// The guessed commit MB and cores per alt for an FPS cap, from the preset with the nearest cap; None is uncapped.
pub fn guess_per_client(fps_cap: Option<u16>) -> (f64, f64) {
    match fps_cap {
        Some(0..=10) => PER_CLIENT_MAX_ALTS,
        Some(11..=30) => PER_CLIENT_BALANCED,
        _ => PER_CLIENT_DEFAULTS,
    }
}

#[derive(Serialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PresetRooms {
    pub max_alts: u32,
    pub balanced: u32,
    pub defaults: u32,
}

#[derive(Serialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RoomSource {
    Tuner,
    Bench,
    #[default]
    Guess,
}

/// Where each preset's room comes from: the Tuner's measured costs, the Measure benchmark, or this PC's specs.
#[derive(Serialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PresetSources {
    pub max_alts: RoomSource,
    pub balanced: RoomSource,
    pub defaults: RoomSource,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Specs {
    pub cpu: String,
    pub threads: u32,
    pub ram_mb: f64,
    pub gpu: Option<String>,
    pub vram_mb: f64,
    pub integrated: bool,
    pub rooms: PresetRooms,
    pub source: PresetSources,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub per_mb: f64,
    pub per_cores: f64,
    pub at: i64,
    pub ram_mb: f64,
    pub cores: u32,
}

pub type MeasuredRooms = std::collections::BTreeMap<String, Measured>;

pub const PRESET_IDS: [&str; 3] = ["maxAlts", "balanced", "defaults"];

pub fn worth_saving(b: &Bench) -> bool {
    b.clients >= 2 && b.per_mb > 0.0 && b.per_cores > 0.0
}

fn fits_pc(m: &Measured, ram_mb: f64, cores: u32) -> bool {
    m.cores == cores && (m.ram_mb - ram_mb).abs() <= 0.02 * ram_mb && m.per_mb > 0.0 && m.per_cores > 0.0
}

/// Room per preset from the Tuner's measured costs (MB, cores per alt, in `PRESET_IDS` order) first, then the Measure benchmark, then the guesses.
pub fn spec_rooms(ram_mb: f64, other_mb: f64, cores: u32, other_cores: f64, tuner: &[Option<(f64, f64)>; 3], measured: &MeasuredRooms) -> (PresetRooms, PresetSources) {
    let threads = cores;
    let cores = f64::from(cores.max(1));
    let room = |i: usize, guess: (f64, f64)| {
        let bench = measured.get(PRESET_IDS[i]).filter(|m| fits_pc(m, ram_mb, threads)).map(|m| (m.per_mb, m.per_cores));
        let (source, (mb, per_cores)) = match (tuner[i], bench) {
            (Some(t), _) => (RoomSource::Tuner, t),
            (None, Some(b)) => (RoomSource::Bench, b),
            (None, None) => (RoomSource::Guess, guess),
        };
        (fit(ram_mb, other_mb, mb, 0).min(fit(cores, other_cores, per_cores, 0)), source)
    };
    let guesses = [PER_CLIENT_MAX_ALTS, PER_CLIENT_BALANCED, PER_CLIENT_DEFAULTS];
    let [(max_alts, a), (balanced, b), (defaults, d)] = std::array::from_fn(|i| room(i, guesses[i]));
    (PresetRooms { max_alts, balanced, defaults }, PresetSources { max_alts: a, balanced: b, defaults: d })
}

pub fn integrated(vram_mb: f64) -> bool {
    vram_mb < INTEGRATED_BELOW_MB
}

fn mem_limit(mb: f64) -> u32 {
    ((mb / 256.0).ceil() * 256.0).clamp(512.0, 65_536.0) as u32
}

pub fn suggest(b: &Bench, v: &Settings, target: Option<u32>) -> Advice {
    use crate::instances::limits::{fair_cap, spread};
    let n = target.unwrap_or(b.clients).max(1);
    let (nf, cores) = (f64::from(n), f64::from(b.cores.max(1)));
    let free = if b.free_cores > 0.0 { b.clients.saturating_sub(b.background) } else { 0 };
    let ram_ratio = (nf * b.per_mb + b.other_mb) / b.ram_mb.max(1.0);
    let kept = free.min(n);
    let free_share = if free > 0 { b.free_cores * f64::from(kept) / f64::from(free) } else { 0.0 };
    let cpu_ratio = (free_share + f64::from(n - kept) * b.per_cores + b.other_cores) / cores;
    let worst = ram_ratio.max(cpu_ratio);
    let tier = if worst < LIGHT_BELOW { Tier::Light } else if worst < TIGHT_BELOW { Tier::Tight } else { Tier::Over };
    let room = [(b.ram_mb, b.other_mb, b.per_mb, 0), (cores, b.other_cores + b.free_cores, b.per_cores, free)]
        .into_iter()
        .filter(|&(_, _, per, _)| per > 0.0)
        .map(|(all, other, per, fixed)| fit(all, other, per, fixed))
        .min();
    let busy = tier != Tier::Light;
    let over = tier == Tier::Over;
    let gpu = b.gpu_peak.unwrap_or(0.0);

    let mut out = Vec::new();
    let mut add = |id, params: &[(&str, f64)], profile: Profile| match applied(&profile, v) {
        Ok(after) if after != *v || profile.preview_fps.is_some() => {
            out.push(Suggestion { id, params: params.iter().map(|&(k, x)| (k.to_owned(), x)).collect(), profile })
        }
        Ok(_) => {}
        Err(e) => log::warn!("benchmark: dropped suggestion {id:?}: {e}"),
    };

    let step = match tier {
        Tier::Light if n <= 2 => 0,
        Tier::Light => 1,
        Tier::Tight => 2,
        Tier::Over => 3,
    };
    let gpu_busy = gpu >= GPU_BUSY;
    let fps = FPS_STEPS[(step + usize::from(gpu_busy)).min(FPS_STEPS.len() - 1)];
    let fps = if v.fps_cap == 0 { fps } else { v.fps_cap.min(fps) };
    let gpu_param: &[(&str, f64)] = if gpu_busy { &[("gpu", gpu)] } else { &[] };
    add(SuggestionId::FpsCap, &[&[("fps", f64::from(fps))], gpu_param].concat(), Profile { fps_cap: Some(fps), ..Profile::default() });
    if busy || gpu >= GPU_LOW_GRAPHICS {
        let why: &[(&str, f64)] = if busy { &[] } else { &[("gpu", gpu)] };
        add(SuggestionId::LowGraphics, why, Profile { low_graphics: Some(true), ..Profile::default() });
    }
    if busy {
        let mut f = RenderFlags { msaa: Msaa::X1, texture: TextureQuality::Lowest, no_grass: true, lowest_frm: true, ..v.render_flags };
        if over {
            (f.gray_sky, f.pause_voxelizer) = (true, true);
        }
        add(SuggestionId::LighterRendering, &[], Profile { lighter_rendering: Some(true), render_flags: Some(f), ..Profile::default() });
    }
    if over || (busy && n >= MINIMIZE_FROM) {
        add(SuggestionId::MinimizeOnLaunch, &[("n", nf)], Profile { minimize_on_launch: Some(true), ..Profile::default() });
    }
    if over && v.window_layout == WindowLayout::Off {
        let (w, h) = (v.micro_width.min(TINY.0), v.micro_height.min(TINY.1));
        let p = Profile { tiny_on_launch: Some(true), micro_width: Some(w), micro_height: Some(h), ..Profile::default() };
        add(SuggestionId::TinyOnLaunch, &[("width", f64::from(w)), ("height", f64::from(h))], p);
    }
    if busy && n >= MUTE_FROM {
        add(SuggestionId::MuteOnLaunch, &[("n", nf)], Profile { mute_on_launch: Some(true), ..Profile::default() });
    }
    if n >= 2 && (spread(0, n, b.cores).is_some() || b.caps == Caps::Refused) {
        add(SuggestionId::AutoSpread, &[("n", nf), ("cores", cores)], Profile { auto_spread: Some(true), ..Profile::default() });
    }
    if n >= 2 && b.caps != Caps::Refused && cpu_ratio >= TIGHT_BELOW {
        add(SuggestionId::FairCap, &[("cap", f64::from(fair_cap(n, b.cores))), ("n", nf)], Profile { fair_cap: Some(true), ..Profile::default() });
    }
    if n >= 2 && busy {
        let bg = v.adaptive.background;
        let cap = if over { BG_CAP.1 } else { BG_CAP.0 };
        let cpu_cap = match b.caps {
            Caps::Refused => bg.cpu_cap.filter(|_| v.adaptive.enabled),
            _ => Some(bg.cpu_cap.map_or(cap, |c| c.min(cap))),
        };
        let a = Adaptive { enabled: true, background: Limits { cpu_cap, eco: true, ..bg } };
        let params: &[(&str, f64)] = if b.caps == Caps::Refused { &[] } else { &[("cap", f64::from(cpu_cap.unwrap_or(cap)))] };
        add(SuggestionId::Adaptive, params, Profile { adaptive: Some(a), ..Profile::default() });
    }
    let ram_tight = ram_ratio >= TIGHT_BELOW || b.mem_restarts > 0;
    let trim = if ram_tight { Some(15) } else if ram_ratio >= LIGHT_BELOW { Some(30) } else { None };
    if let Some(t) = trim {
        let t = if v.trim_every_min == 0 { t } else { v.trim_every_min.min(t) };
        add(SuggestionId::TrimEveryMin, &[("min", f64::from(t))], Profile { trim_every_min: Some(t), ..Profile::default() });
    }
    let mut throttle = v.mem_throttle.mb;
    if ram_tight && v.mem_throttle.mb == 0 && b.caps != Caps::Refused {
        let mut mb = mem_limit(b.peak_private_mb * THROTTLE_X);
        if v.mem_restart_mb > 0 {
            mb = mb.min(((f64::from(v.mem_restart_mb) * THROTTLE_UNDER_RESTART / 256.0).floor() * 256.0) as u32);
        }
        if mb >= 512 {
            throttle = mb;
            let t = MemThrottle { mb, cpu_cap: v.mem_throttle.cpu_cap.min(THROTTLE_CAP) };
            add(SuggestionId::MemThrottle, &[("mb", f64::from(mb)), ("peak", b.peak_private_mb)], Profile { mem_throttle: Some(t), ..Profile::default() });
        }
    }
    let crashed = b.long_crashes >= LONG_CRASHES;
    if (ram_ratio >= 1.0 || crashed) && v.mem_restart_mb == 0 {
        let mb = mem_limit((b.peak_private_mb * RESTART_X).max(RESTART_MIN_MB).max(f64::from(throttle) + 512.0));
        let why: &[(&str, f64)] = if crashed { &[("crashes", f64::from(b.long_crashes))] } else { &[] };
        add(SuggestionId::MemRestart, &[&[("mb", f64::from(mb))], why].concat(), Profile { mem_restart_mb: Some(mb), ..Profile::default() });
    }
    if busy {
        let fps = if over { 0 } else { 5 };
        add(SuggestionId::PreviewFps, &[("fps", f64::from(fps))], Profile { preview_fps: Some(fps), ..Profile::default() });
    }
    Advice { n, tier, ram_ratio, cpu_ratio, room, suggestions: out }
}

const ADMIT_BELOW: f64 = 0.90;
const FALLBACK_CLIENT_MB: f64 = 1500.0;

pub fn client_cost(private_mb: &[f64]) -> f64 {
    if private_mb.is_empty() { FALLBACK_CLIENT_MB } else { private_mb.iter().sum::<f64>() / private_mb.len() as f64 }
}

pub fn room_for_one(p: &crate::instances::metrics::Pressure, cost_mb: f64) -> bool {
    let (commit, limit, avail) = (p.commit_mb as f64, p.limit_mb as f64, p.avail_mb as f64);
    !(limit > 0.0 && commit + cost_mb > ADMIT_BELOW * limit && avail < cost_mb)
}

const INSIGHT_WINDOW_MS: i64 = 7 * 24 * 3_600_000;
const GAME_KICK: u32 = 267;
const KICKS_FOR_INSIGHT: usize = 2;
const MEM_RESTARTS_FOR_INSIGHT: usize = 3;

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum InsightId {
    IdleKick,
    GroupMemory,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Insight {
    pub id: InsightId,
    pub key: String,
    pub params: std::collections::BTreeMap<String, f64>,
    pub place_id: Option<i64>,
    pub group_id: Option<i64>,
    pub anti_afk: Option<crate::model::AntiAfk>,
    pub profile: Option<Profile>,
    pub account_ids: Vec<i64>,
}

fn lighter_fix(v: &Settings) -> Profile {
    let render_flags = RenderFlags { texture: TextureQuality::Lowest, ..v.render_flags };
    Profile { low_graphics: Some(true), lighter_rendering: Some(true), render_flags: Some(render_flags), ..Profile::default() }
}

fn has_fix(own: Option<&Profile>, v: &Settings) -> bool {
    own.and_then(|p| p.low_graphics).unwrap_or(v.low_graphics)
        && own.and_then(|p| p.lighter_rendering).unwrap_or(v.lighter_rendering)
        && own.and_then(|p| p.render_flags).unwrap_or(v.render_flags).texture == TextureQuality::Lowest
}

pub fn insights(crashes: &[crate::model::Crash], accounts: &[(i64, Vec<i64>, Option<Profile>)], v: &Settings, now: i64, dismissed: &[String]) -> Vec<Insight> {
    use std::collections::BTreeMap;
    let recent: Vec<_> = crashes.iter().filter(|c| c.at >= now - INSIGHT_WINDOW_MS).collect();
    let mut out = Vec::new();

    let mut kicks: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for c in &recent {
        if let Some(place) = c.place_id
            && c.reason.as_deref().and_then(crate::instances::reasons::code_of) == Some(GAME_KICK)
        {
            kicks.entry(place).or_default().push(c.uptime_ms);
        }
    }
    for (place, mut ups) in kicks.into_iter().filter(|(_, u)| u.len() >= KICKS_FOR_INSIGHT) {
        ups.sort_unstable();
        let mid = ups.len() / 2;
        let median_ms = if ups.len() % 2 == 0 { (ups[mid - 1] + ups[mid]) as f64 / 2.0 } else { ups[mid] as f64 };
        let minutes = median_ms / 60_000.0;
        let a = v.anti_afk;
        if a.enabled && f64::from(a.interval_min) < minutes {
            continue;
        }
        let interval_min = (minutes - 2.0).round().clamp(1.0, 19.0) as u32;
        let fix = crate::model::AntiAfk { enabled: true, interval_min };
        if fix == a {
            continue;
        }
        out.push(Insight {
            id: InsightId::IdleKick,
            key: format!("idleKick:{place}"),
            params: BTreeMap::from([("n".to_owned(), ups.len() as f64), ("minutes".to_owned(), minutes)]),
            place_id: Some(place),
            group_id: None,
            anti_afk: Some(fix),
            profile: None,
            account_ids: Vec::new(),
        });
    }

    let fix = lighter_fix(v);
    let mut groups: BTreeMap<i64, usize> = BTreeMap::new();
    for c in recent.iter().filter(|c| c.kind == crate::model::CrashKind::Mem) {
        for (_, ids, _) in accounts.iter().filter(|(id, _, _)| *id == c.account_id) {
            for g in ids {
                *groups.entry(*g).or_default() += 1;
            }
        }
    }
    for (group, n) in groups.into_iter().filter(|&(_, n)| n >= MEM_RESTARTS_FOR_INSIGHT) {
        let members: Vec<_> = accounts.iter().filter(|(_, ids, _)| ids.contains(&group)).collect();
        if members.iter().all(|(_, _, own)| has_fix(own.as_ref(), v)) {
            continue;
        }
        out.push(Insight {
            id: InsightId::GroupMemory,
            key: format!("groupMem:{group}"),
            params: BTreeMap::from([("n".to_owned(), n as f64)]),
            place_id: None,
            group_id: Some(group),
            anti_afk: None,
            profile: Some(fix.clone()),
            account_ids: members.iter().map(|(id, _, _)| *id).collect(),
        });
    }

    out.retain(|i| !dismissed.contains(&i.key));
    out
}

const MAX_DISMISSED: usize = 100;

pub fn dismiss(mut dismissed: Vec<String>, key: String) -> Vec<String> {
    dismissed.retain(|k| *k != key);
    dismissed.push(key);
    let extra = dismissed.len().saturating_sub(MAX_DISMISSED);
    dismissed.drain(..extra);
    dismissed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_waits_only_when_commit_is_nearly_full_and_ram_is_short() {
        use crate::instances::metrics::Pressure;
        let p = |commit_mb, limit_mb, avail_mb| Pressure { commit_mb, limit_mb, avail_mb };
        assert!(!room_for_one(&p(15_000, 16_000, 800), 1_500.0), "over 90% and little RAM");
        assert!(room_for_one(&p(15_000, 16_000, 4_000), 1_500.0), "a managed page file grows into free RAM");
        assert!(room_for_one(&p(10_000, 16_000, 800), 1_500.0), "plenty of commit");
        assert!(room_for_one(&p(0, 0, 0), 1_500.0), "unreadable");
        assert_eq!(client_cost(&[]), FALLBACK_CLIENT_MB);
        assert_eq!(client_cost(&[1_000.0, 2_000.0]), 1_500.0);
    }

    #[test]
    fn an_accounts_profile_goes_over_settings_except_what_clients_share() {
        let v = Settings { fps_cap: 60, fair_cap: false, trim_every_min: 30, ..Settings::default() };
        assert_eq!(*overlay(&v, None), v);
        let p = Profile { fps_cap: Some(10), tiny_on_launch: Some(true), mem_restart_mb: Some(2048), fair_cap: Some(true), trim_every_min: Some(5), ..Profile::default() };
        let own = overlay(&v, Some(&p));
        assert_eq!((own.fps_cap, own.tiny_on_launch, own.mem_restart_mb), (10, true, 2048));
        assert_eq!((own.fair_cap, own.trim_every_min), (false, 30), "shared by every client: the ones in Settings");
        assert_eq!(own.low_graphics, v.low_graphics, "not in the profile: as it is");
        let kept = per_client(p);
        assert_eq!((kept.fps_cap, kept.fair_cap, kept.trim_every_min), (Some(10), None, None));
    }

    #[test]
    fn an_accounts_profile_beats_a_game_rule_which_beats_settings() {
        let v = Settings { fps_cap: 60, fair_cap: false, trim_every_min: 30, ..Settings::default() };
        assert!(matches!(layered(&v, None, None), std::borrow::Cow::Borrowed(_)));
        let rule = Profile { fps_cap: Some(10), tiny_on_launch: Some(true), fair_cap: Some(true), trim_every_min: Some(5), ..Profile::default() };
        let own = Profile { fps_cap: Some(30), ..Profile::default() };
        let both = layered(&v, Some(&rule), Some(&own));
        assert_eq!((both.fps_cap, both.tiny_on_launch), (30, true));
        assert_eq!(layered(&v, Some(&rule), None).fps_cap, 10);
        assert_eq!(layered(&v, None, Some(&own)).fps_cap, 30);
        assert_eq!((both.fair_cap, both.trim_every_min), (false, 30), "shared by every client: the ones in Settings");
    }

    #[test]
    fn a_profile_round_trips() {
        let v = Settings { fps_cap: 30, mem_restart_mb: 2048, fair_cap: true, gpu: Gpu::HighPerformance, ..Settings::default() };
        let p = parse(&of(&v, Some(5), 1), &Settings::default()).unwrap();
        assert_eq!(p.fps_cap, Some(30));
        assert_eq!(p.mem_restart_mb, Some(2048));
        assert_eq!(p.lighter_rendering, Some(true));
        assert_eq!((p.fair_cap, p.preview_fps), (Some(true), Some(5)));
        let mut applied = Settings::default();
        crate::commands::apply_performance(&mut applied, &patch_of(&p)).unwrap();
        assert_eq!(applied, v, "applying it gives the same settings");
    }

    #[test]
    fn a_profile_from_before_park_minimized_went_still_loads() {
        let v = Settings::default();
        let old = of(&v, None, 1).replacen("\"fpsCap\":", "\"parkMinimized\":true,\"fpsCap\":", 1);
        assert!(old.contains("parkMinimized"));
        assert_eq!(parse(&old, &v).unwrap().fps_cap, Some(v.fps_cap));
    }

    #[test]
    fn refuses_what_isnt_a_valid_profile() {
        let s = Settings::default();
        for bad in ["", "not json", "{}", r#"{"format":"roalt-backup","version":1}"#, "[1]"] {
            assert!(parse(bad, &s).is_err(), "{bad}");
        }
        assert!(parse(r#"{"format":"roalt-performance","version":2}"#, &s).is_err(), "newer");
        assert!(parse(r#"{"format":"roalt-performance","version":1,"settings":{"fpsCap":2}}"#, &s).is_err(), "out of range");
        assert!(parse(r#"{"format":"roalt-performance","version":1,"settings":{"memRestartMb":100}}"#, &s).is_err());
        assert!(parse(&"x".repeat(MAX_BYTES + 1), &s).is_err(), "too big");
    }

    #[test]
    fn reads_benchmark_settings_codes() {
        let s = Settings::default();
        let parked = parse("LAB1-eyJmcHNDYXAiOjEwLCJsb3dHcmFwaGljcyI6dHJ1ZSwibWluaW1pemVPbkxhdW5jaCI6dHJ1ZSwibXV0ZU9uTGF1bmNoIjp0cnVlfQ", &s).unwrap();
        assert_eq!((parked.fps_cap, parked.low_graphics, parked.minimize_on_launch, parked.mute_on_launch), (Some(10), Some(true), Some(true), Some(true)));
        assert_eq!(parked.micro_width, None);
        let watch = parse("  LAB1-eyJmcHNDYXAiOjE1LCJsb3dHcmFwaGljcyI6dHJ1ZSwidGlueU9uTGF1bmNoIjp0cnVlLCJtaWNyb1dpZHRoIjoyNDAsIm1pY3JvSGVpZ2h0IjoxODAsIm11dGVPbkxhdW5jaCI6dHJ1ZX0\n", &s).unwrap();
        assert_eq!((watch.micro_width, watch.micro_height, watch.tiny_on_launch), (Some(240), Some(180), Some(true)));
        for bad in ["LAB1-", "LAB1-!!!", "LAB1-W10", "LAB2-eyJmcHNDYXAiOjEwfQ"] {
            assert!(parse(bad, &s).is_err(), "{bad}");
        }
        let out_of_range = format!("LAB1-{}", URL_SAFE_NO_PAD.encode(r#"{"fpsCap":2}"#));
        assert!(parse(&out_of_range, &s).is_err());
    }

    #[test]
    fn what_isnt_in_it_stays_out_and_cores_dont_travel() {
        let text = r#"{"format":"roalt-performance","version":1,"settings":{"fpsCap":15,"adaptive":{"enabled":true,"background":{"cpuCap":25,"eco":true,"affinity":1}}}}"#;
        let p = parse(text, &Settings::default()).unwrap();
        assert_eq!(p.adaptive.unwrap().background.affinity, None);
        let json = serde_json::to_value(parse(r#"{"format":"roalt-performance","version":1,"settings":{"fpsCap":15}}"#, &Settings::default()).unwrap()).unwrap();
        assert_eq!(json, serde_json::json!({ "fpsCap": 15 }), "no nulls for the UI to save");
    }

    #[test]
    fn carries_only_performance_settings() {
        let text = r#"{"format":"roalt-performance","version":1,"settings":{"fpsCap":15,"launchArgs":"--evil","panicHotkey":"Ctrl+A","previewFps":45},"extra":1}"#;
        let p = parse(text, &Settings::default()).unwrap();
        assert_eq!(p, Profile { fps_cap: Some(15), ..Default::default() }, "unknown keys and a bad preview rate are dropped");
        let patch = patch_of(&p);
        assert!(patch.launch_args.is_none() && patch.panic_hotkey.is_none());
    }

    #[test]
    fn specs_fit_fewer_clients_as_presets_get_heavier() {
        let (r, source) = spec_rooms(16_384.0, 3_072.0, 12, 0.5, &NO_TUNER, &MeasuredRooms::new());
        assert_eq!(source, PresetSources::default());
        assert_eq!(r.max_alts, 18);
        assert_eq!(r.balanced, 12);
        assert_eq!(r.defaults, 7);
        assert!(r.max_alts >= r.balanced && r.balanced >= r.defaults);
    }

    #[test]
    fn specs_of_a_full_pc_fit_none() {
        let none = MeasuredRooms::new();
        assert_eq!(spec_rooms(8_192.0, 8_000.0, 4, 0.0, &NO_TUNER, &none).0, PresetRooms::default());
        assert_eq!(spec_rooms(16_384.0, 0.0, 4, 4.0, &NO_TUNER, &none).0, PresetRooms::default(), "the CPU is full");
        assert_eq!(spec_rooms(0.0, 0.0, 0, 0.0, &NO_TUNER, &none).0, PresetRooms::default(), "nothing read");
    }

    const NO_TUNER: [Option<(f64, f64)>; 3] = [None; 3];

    #[test]
    fn a_measured_preset_replaces_only_its_guess_on_the_same_pc() {
        let m = Measured { per_mb: 1_000.0, per_cores: 0.5, at: 1, ram_mb: 16_384.0, cores: 12 };
        let rooms = MeasuredRooms::from([("maxAlts".to_owned(), m)]);
        let bench = PresetSources { max_alts: RoomSource::Bench, ..PresetSources::default() };
        let (guessed, _) = spec_rooms(16_384.0, 3_072.0, 12, 0.5, &NO_TUNER, &MeasuredRooms::new());
        let (r, source) = spec_rooms(16_384.0, 3_072.0, 12, 0.5, &NO_TUNER, &rooms);
        assert_eq!(source, bench);
        assert_eq!(r.max_alts, 10, "RAM: (0.85 * 16384 - 3072) / 1000");
        assert_eq!((r.balanced, r.defaults), (guessed.balanced, guessed.defaults));
        let close = spec_rooms(16_100.0, 3_072.0, 12, 0.5, &NO_TUNER, &rooms);
        assert_eq!(close.1, bench, "within 2 % of the RAM");
        for (ram, cores) in [(32_768.0, 12), (16_384.0, 16)] {
            let (other, source) = spec_rooms(ram, 3_072.0, cores, 0.5, &NO_TUNER, &rooms);
            assert_eq!(source, PresetSources::default(), "{ram} MB, {cores} threads: another PC");
            assert_eq!(other, spec_rooms(ram, 3_072.0, cores, 0.5, &NO_TUNER, &MeasuredRooms::new()).0);
        }
        let zero = MeasuredRooms::from([("maxAlts".to_owned(), Measured { per_mb: 0.0, ..m })]);
        assert_eq!(spec_rooms(16_384.0, 3_072.0, 12, 0.5, &NO_TUNER, &zero).1, PresetSources::default());
    }

    #[test]
    fn the_tuner_beats_the_benchmark_which_beats_the_guess() {
        let m = Measured { per_mb: 1_000.0, per_cores: 0.5, at: 1, ram_mb: 16_384.0, cores: 12 };
        let rooms = MeasuredRooms::from([("maxAlts".to_owned(), m), ("balanced".to_owned(), m)]);
        let tuner = [Some((500.0, 0.25)), None, None];
        let (r, source) = spec_rooms(16_384.0, 3_072.0, 12, 0.5, &tuner, &rooms);
        assert_eq!(source, PresetSources { max_alts: RoomSource::Tuner, balanced: RoomSource::Bench, defaults: RoomSource::Guess });
        assert_eq!(r.max_alts, 21, "RAM: (0.85 * 16384 - 3072) / 500");
        assert_eq!(r.balanced, 10);
        assert_eq!(r.defaults, spec_rooms(16_384.0, 3_072.0, 12, 0.5, &NO_TUNER, &MeasuredRooms::new()).0.defaults);
        let (r, source) = spec_rooms(32_768.0, 3_072.0, 16, 0.5, &tuner, &rooms);
        assert_eq!(source.max_alts, RoomSource::Tuner, "the Tuner's costs are this PC's already");
        assert!(r.max_alts > 0);
    }

    #[test]
    fn measured_rooms_saved_before_the_tuner_still_read() {
        let old = r#"{"maxAlts":{"per_mb":1000.0,"per_cores":0.5,"at":1700000000000,"ram_mb":16384.0,"cores":12}}"#;
        let rooms: MeasuredRooms = serde_json::from_str(old).unwrap();
        assert_eq!(rooms["maxAlts"], Measured { per_mb: 1_000.0, per_cores: 0.5, at: 1_700_000_000_000, ram_mb: 16_384.0, cores: 12 });
        assert_eq!(spec_rooms(16_384.0, 3_072.0, 12, 0.5, &NO_TUNER, &rooms).1.max_alts, RoomSource::Bench);
    }

    #[test]
    fn only_two_clients_with_costs_are_worth_saving() {
        let b = pc(8, 16.0, 2, 1_200.0, 0.4);
        assert!(worth_saving(&b));
        assert!(!worth_saving(&Bench { clients: 1, ..b.clone() }));
        assert!(!worth_saving(&Bench { per_mb: 0.0, ..b.clone() }));
        assert!(!worth_saving(&Bench { per_cores: 0.0, ..b }));
    }

    #[test]
    fn measured_rooms_round_trip() {
        let rooms = MeasuredRooms::from([("balanced".to_owned(), Measured { per_mb: 900.5, per_cores: 0.25, at: 1_700_000_000_000, ram_mb: 16_302.4, cores: 8 })]);
        let back: MeasuredRooms = serde_json::from_str(&serde_json::to_string(&rooms).unwrap()).unwrap();
        assert_eq!(back, rooms);
    }

    #[test]
    fn small_video_memory_is_integrated() {
        assert!(integrated(128.0));
        assert!(integrated(0.0));
        assert!(!integrated(4_096.0));
    }

    fn pc(cores: u32, ram_gb: f64, clients: u32, per_mb: f64, per_cores: f64) -> Bench {
        Bench { cores, ram_mb: ram_gb * 1024.0, clients, background: clients, per_mb, peak_private_mb: per_mb * 1.3, per_cores, other_mb: 1500.0, other_cores: 0.5, ..Bench::default() }
    }

    fn find(a: &Advice, id: SuggestionId) -> Option<&Profile> {
        a.suggestions.iter().find(|s| s.id == id).map(|s| &s.profile)
    }

    #[test]
    fn plenty_of_room_caps_fps_and_spreads() {
        let a = suggest(&pc(16, 32.0, 2, 1000.0, 0.5), &Settings::default(), None);
        assert_eq!((a.n, a.tier), (2, Tier::Light));
        assert_eq!(find(&a, SuggestionId::FpsCap).unwrap().fps_cap, Some(60));
        assert!(find(&a, SuggestionId::AutoSpread).is_some());
        for id in [SuggestionId::FairCap, SuggestionId::MemThrottle, SuggestionId::MemRestart, SuggestionId::Adaptive, SuggestionId::PreviewFps] {
            assert!(find(&a, id).is_none(), "{id:?}");
        }
    }

    #[test]
    fn over_the_limit_turns_on_the_heavy_ones() {
        let a = suggest(&pc(4, 8.0, 6, 1000.0, 0.5), &Settings::default(), None);
        assert_eq!(a.tier, Tier::Over);
        assert_eq!(find(&a, SuggestionId::FpsCap).unwrap().fps_cap, Some(10));
        let tiny = find(&a, SuggestionId::TinyOnLaunch).unwrap();
        assert_eq!((tiny.micro_width, tiny.micro_height), (Some(240), Some(180)));
        assert_eq!(find(&a, SuggestionId::MinimizeOnLaunch).unwrap().minimize_on_launch, Some(true));
        assert_eq!(find(&a, SuggestionId::MuteOnLaunch).unwrap().mute_on_launch, Some(true));
        assert_eq!(find(&a, SuggestionId::Adaptive).unwrap().adaptive.unwrap().background.cpu_cap, Some(10));
        assert!(find(&a, SuggestionId::FairCap).is_some());
        assert_eq!(find(&a, SuggestionId::TrimEveryMin).unwrap().trim_every_min, Some(15));
        assert!(find(&a, SuggestionId::MemThrottle).unwrap().mem_throttle.unwrap().mb >= 512);
        assert!(find(&a, SuggestionId::MemRestart).is_none(), "under all the RAM, no long-run crashes");
        assert_eq!(find(&a, SuggestionId::PreviewFps).unwrap().preview_fps, Some(0), "previews Off");
        assert!(find(&a, SuggestionId::AutoSpread).is_none(), "4 cores can't give 6 clients two each");
    }

    #[test]
    fn a_busy_gpu_lowers_the_fps_cap_a_step() {
        let b = Bench { gpu_peak: Some(85.0), ..pc(16, 32.0, 2, 1000.0, 0.5) };
        let a = suggest(&b, &Settings::default(), None);
        let s = a.suggestions.iter().find(|s| s.id == SuggestionId::FpsCap).unwrap();
        assert_eq!((s.profile.fps_cap, s.params.get("gpu")), (Some(30), Some(&85.0)));
    }

    #[test]
    fn refused_caps_get_no_fair_cap_but_pinning() {
        let b = Bench { caps: Caps::Refused, ..pc(4, 8.0, 6, 1000.0, 0.5) };
        let a = suggest(&b, &Settings::default(), None);
        assert!(find(&a, SuggestionId::FairCap).is_none());
        assert_eq!(find(&a, SuggestionId::Adaptive).unwrap().adaptive.unwrap().background.cpu_cap, None);
        assert!(find(&a, SuggestionId::AutoSpread).is_some());
        assert!(find(&a, SuggestionId::MemThrottle).is_none(), "it holds by a CPU cap");
    }

    #[test]
    fn the_throttle_stays_under_a_restart_limit_thats_on() {
        let v = Settings { mem_restart_mb: 2048, ..Settings::default() };
        let b = Bench { mem_restarts: 1, peak_private_mb: 2000.0, ..pc(16, 32.0, 2, 1000.0, 0.5) };
        let mb = find(&suggest(&b, &v, None), SuggestionId::MemThrottle).unwrap().mem_throttle.unwrap().mb;
        assert!((512..2048).contains(&mb), "{mb}");
        let v = Settings { mem_restart_mb: 600, ..Settings::default() };
        assert!(find(&suggest(&b, &v, None), SuggestionId::MemThrottle).is_none(), "no room under it");
    }

    #[test]
    fn memory_restarts_seen_throttle_and_trim_but_long_crashes_restart() {
        let b = Bench { mem_restarts: 2, ..pc(16, 32.0, 2, 1000.0, 0.5) };
        let a = suggest(&b, &Settings::default(), None);
        assert_eq!(find(&a, SuggestionId::TrimEveryMin).unwrap().trim_every_min, Some(15));
        assert!(find(&a, SuggestionId::MemThrottle).is_some());
        assert!(find(&a, SuggestionId::MemRestart).is_none(), "its own restarts don't justify restarts");

        let b = Bench { long_crashes: 2, ..pc(4, 8.0, 6, 3000.0, 0.5) };
        let a = suggest(&b, &Settings::default(), None);
        let throttle = find(&a, SuggestionId::MemThrottle).unwrap().mem_throttle.unwrap().mb;
        let restart = find(&a, SuggestionId::MemRestart).unwrap().mem_restart_mb.unwrap();
        assert!(restart >= throttle + 512 && (512..=65_536).contains(&throttle) && (512..=65_536).contains(&restart));
    }

    #[test]
    fn a_window_layout_gets_no_tiny() {
        let v = Settings { window_layout: WindowLayout::Fit, ..Settings::default() };
        assert!(find(&suggest(&pc(4, 8.0, 6, 1000.0, 0.5), &v, None), SuggestionId::TinyOnLaunch).is_none());
    }

    #[test]
    fn stronger_settings_stay() {
        let v = Settings { fps_cap: 5, trim_every_min: 5, ..Settings::default() };
        let a = suggest(&pc(4, 8.0, 6, 1000.0, 0.5), &v, None);
        assert!(find(&a, SuggestionId::FpsCap).is_none() && find(&a, SuggestionId::TrimEveryMin).is_none());
    }

    #[test]
    fn room_never_goes_negative_nor_divides_by_zero() {
        let b = Bench { other_mb: 30_000.0, ..pc(8, 16.0, 2, 1000.0, 0.0) };
        let a = suggest(&b, &Settings::default(), Some(3));
        assert_eq!((a.n, a.room), (3, Some(0)));
        assert!(a.ram_ratio.is_finite() && a.cpu_ratio.is_finite());
        let a = suggest(&Bench::default(), &Settings::default(), Some(0));
        assert_eq!((a.n, a.room), (1, None));
        assert!(a.ram_ratio.is_finite() && a.cpu_ratio.is_finite());
    }

    #[test]
    fn every_suggestion_on_any_pc_is_valid() {
        let v = Settings::default();
        for cores in [2, 4, 8, 16, 32] {
            for ram_gb in [4.0, 8.0, 16.0, 64.0] {
                for per_mb in [300.0, 1000.0, 2000.0, 4000.0] {
                    for caps in [Caps::Works, Caps::Refused, Caps::Unknown] {
                        for n in 1..=40 {
                            let b = Bench { caps, gpu_peak: Some(f64::from(n) * 3.0), mem_restarts: n % 2, long_crashes: n % 3, ..pc(cores, ram_gb, n, per_mb, 0.4) };
                            let a = suggest(&b, &v, None);
                            let mut all = v.clone();
                            for s in &a.suggestions {
                                check(&s.profile, &v).unwrap();
                                all = applied(&s.profile, &all).unwrap();
                                assert!(s.profile.adaptive.is_none_or(|a| a.background.affinity.is_none()));
                                assert!(s.profile.fps_cap.is_none_or(|f| f % 5 == 0));
                                assert!(s.profile.preview_fps.is_none_or(|f| PREVIEW_FPS.contains(&f)));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_benchmark_splits_background_from_free() {
        use crate::model::{ClientMetrics, SystemUsage};
        let m = |cpu, mb, gpu| ClientMetrics {
            instance_id: String::new(), pid: 1, cpu_pct: Some(cpu), memory_mb: mb, private_mb: mb * 2.0,
            read_bps: None, write_bps: None, gpu_pct: gpu, gpu_mem_mb: None, fps: None, fps_low: None, frame_why: None,
        };
        let round = |gpu| Round {
            games: vec![(m(5.0, 1000.0, gpu), true), (m(20.0, 2000.0, Some(30.0)), false)],
            clients_mb: 3000.0,
            clients_cpu: 25.0,
            system: SystemUsage { cpu_pct: Some(40.0), mem_used_mb: 7000.0, mem_total_mb: 16_384.0 },
        };
        let b = measured(&[round(Some(10.0)), round(None)], 8);
        assert_eq!((b.clients, b.background, b.ram_mb), (2, 1, 16_384.0));
        assert_eq!((b.per_mb, b.peak_private_mb), (1500.0, 4000.0));
        assert!((b.per_cores - 0.4).abs() < 1e-9, "the background client's 5 % of 8 cores");
        assert!((b.free_cores - 1.6).abs() < 1e-9, "the played client's 20 % of 8 cores");
        assert!((b.other_cores - 1.2).abs() < 1e-9 && b.other_mb == 4000.0);
        assert_eq!(b.gpu_peak, Some(40.0));
        assert_eq!(measured(&[], 8).per_mb, 0.0);
    }

    #[test]
    fn the_played_clients_cpu_counts() {
        use crate::model::{ClientMetrics, SystemUsage};
        let m = |cpu| ClientMetrics {
            instance_id: String::new(), pid: 1, cpu_pct: Some(cpu), memory_mb: 500.0, private_mb: 600.0,
            read_bps: None, write_bps: None, gpu_pct: None, gpu_mem_mb: None, fps: None, fps_low: None, frame_why: None,
        };
        let mut games = vec![(m(50.0), false)];
        games.extend((0..5).map(|_| (m(5.0), true)));
        let round = Round { games, clients_mb: 3000.0, clients_cpu: 75.0, system: SystemUsage { cpu_pct: Some(85.0), mem_used_mb: 8000.0, mem_total_mb: 65_536.0 } };
        let b = measured(&[round], 4);
        let a = suggest(&b, &Settings::default(), None);
        assert_eq!(a.tier, Tier::Over, "{}", a.cpu_ratio);
        assert_eq!(a.room, Some(6), "1 played + (3.4 - 0.4 - 2) / 0.2 background");
    }

    #[test]
    fn fewer_clients_than_played_count_only_the_kept_ones() {
        let b = Bench { free_cores: 2.0, background: 2, ..pc(4, 64.0, 4, 500.0, 0.5) };
        let a = suggest(&b, &Settings::default(), Some(1));
        assert!((a.cpu_ratio - (1.0 + 0.5) / 4.0).abs() < 1e-9, "{}", a.cpu_ratio);
        let a = suggest(&b, &Settings::default(), Some(3));
        assert!((a.cpu_ratio - (2.0 + 0.5 + 0.5) / 4.0).abs() < 1e-9, "{}", a.cpu_ratio);
    }

    fn crash(account_id: i64, kind: crate::model::CrashKind, at: i64, minutes: i64, reason: Option<&str>, place_id: Option<i64>) -> crate::model::Crash {
        crate::model::Crash {
            id: 0, instance_id: String::new(), account_id, kind, at, uptime_ms: minutes * 60_000, reason: reason.map(str::to_owned),
            place_id, has_log: false, verdict: None, advice: None,
        }
    }

    #[test]
    fn two_idle_kicks_in_one_game_offer_anti_afk_under_their_median() {
        use crate::model::{AntiAfk, CrashKind::Disconnect};
        let now = 10 * INSIGHT_WINDOW_MS;
        let kick = |minutes, reason| crash(1, Disconnect, now - 1000, minutes, Some(reason), Some(42));
        let two = [kick(10, "Sending disconnect with reason: 267"), kick(12, "Disconnection Notification. Reason: 267")];
        let v = Settings::default();
        let got = insights(&two, &[], &v, now, &[]);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].id, got[0].key.as_str(), got[0].place_id), (InsightId::IdleKick, "idleKick:42", Some(42)));
        assert_eq!(got[0].anti_afk, Some(AntiAfk { enabled: true, interval_min: 9 }));
        assert_eq!((got[0].params["n"], got[0].params["minutes"]), (2.0, 11.0));

        let on = Settings { anti_afk: AntiAfk { enabled: true, interval_min: 5 }, ..Settings::default() };
        assert!(insights(&two, &[], &on, now, &[]).is_empty(), "anti-AFK already presses in time");
        let slow = Settings { anti_afk: AntiAfk { enabled: true, interval_min: 15 }, ..Settings::default() };
        assert_eq!(insights(&two, &[], &slow, now, &[])[0].anti_afk, Some(AntiAfk { enabled: true, interval_min: 9 }));
        assert!(insights(&two[..1], &[], &v, now, &[]).is_empty(), "one kick");
        let other = [kick(10, "Sending disconnect with reason: 279"), kick(12, "Sending disconnect with reason: 279")];
        assert!(insights(&other, &[], &v, now, &[]).is_empty(), "not a game kick");
        let old = two.clone().map(|c| crate::model::Crash { at: now - INSIGHT_WINDOW_MS - 1, ..c });
        assert!(insights(&old, &[], &v, now, &[]).is_empty(), "older than a week");
        assert!(insights(&two, &[], &v, now, &["idleKick:42".into()]).is_empty(), "dismissed");
        let quick = [kick(1, "Sending disconnect with reason: 267"), kick(2, "Sending disconnect with reason: 267")];
        assert_eq!(insights(&quick, &[], &v, now, &[])[0].anti_afk, Some(AntiAfk { enabled: true, interval_min: 1 }));
        for c in insights(&quick, &[], &v, now, &[]).iter().chain(&got).filter_map(|i| i.anti_afk) {
            assert!((1..=19).contains(&c.interval_min));
        }
    }

    #[test]
    fn three_memory_restarts_in_a_group_offer_its_accounts_the_lighter_profile() {
        use crate::model::CrashKind::{Crash, Mem};
        let now = 10 * INSIGHT_WINDOW_MS;
        let v = Settings { low_graphics: false, ..Settings::default() };
        let accounts = vec![(1, vec![7]), (2, vec![7, 8]), (3, vec![8]), (4, vec![])].into_iter().map(|(id, g)| (id, g, None)).collect::<Vec<_>>();
        let three = [crash(1, Mem, now, 300, None, None), crash(2, Mem, now, 300, None, None), crash(1, Mem, now, 300, None, None)];
        let got = insights(&three, &accounts, &v, now, &[]);
        assert_eq!(got.len(), 1);
        let i = &got[0];
        assert_eq!((i.id, i.key.as_str(), i.group_id, i.account_ids.as_slice()), (InsightId::GroupMemory, "groupMem:7", Some(7), &[1, 2][..]));
        assert_eq!(i.params["n"], 3.0);
        let p = i.profile.as_ref().unwrap();
        check(p, &v).unwrap();
        assert_eq!((p.low_graphics, p.lighter_rendering, p.render_flags.map(|f| f.texture)), (Some(true), Some(true), Some(TextureQuality::Lowest)));

        assert!(insights(&three[..2], &accounts, &v, now, &[]).is_empty(), "two");
        let crashes = three.clone().map(|c| crate::model::Crash { kind: Crash, ..c });
        assert!(insights(&crashes, &accounts, &v, now, &[]).is_empty(), "not memory restarts");
        assert!(insights(&three, &accounts, &v, now, &["groupMem:7".into()]).is_empty(), "dismissed");
        let fixed: Vec<_> = accounts.iter().map(|(id, g, _)| (*id, g.clone(), Some(p.clone()))).collect();
        assert!(insights(&three, &fixed, &v, now, &[]).is_empty(), "already lighter");
        assert!(insights(&three, &accounts, &Settings::default(), now, &[]).is_empty(), "Settings already lighter");
    }

    #[test]
    fn dismissing_keeps_the_newest_hundred_once_each() {
        let many: Vec<String> = (0..MAX_DISMISSED).map(|i| i.to_string()).collect();
        let kept = dismiss(many, "5".into());
        assert_eq!((kept.len(), kept.last().map(String::as_str)), (MAX_DISMISSED, Some("5")));
        let kept = dismiss(kept, "new".into());
        assert_eq!((kept.len(), kept[0].as_str(), kept.last().map(String::as_str)), (MAX_DISMISSED, "1", Some("new")));
    }
}
