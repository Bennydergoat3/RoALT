pub mod api;
pub mod judge;
pub mod run;

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::performance::Profile;

pub const LAB_PLACE_ID: i64 = 78828428055974;

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[ts(export, rename = "BenchPreset")]
pub enum Preset {
    P,
    W,
    A,
    M,
}

impl Preset {
    pub fn code(self) -> &'static str {
        match self {
            Preset::P => "P",
            Preset::W => "W",
            Preset::A => "A",
            Preset::M => "M",
        }
    }

    pub fn profile(self, main: bool) -> Profile {
        let base = Profile { low_graphics: Some(true), mute_on_launch: Some(true), minimize_on_launch: Some(false), tiny_on_launch: Some(false), ..Profile::default() };
        match self {
            _ if judge::parked(self, main) => Profile { fps_cap: Some(10), minimize_on_launch: Some(true), ..base },
            Preset::W => Profile { fps_cap: Some(15), tiny_on_launch: Some(true), micro_width: Some(240), micro_height: Some(180), ..base },
            Preset::A => Profile { fps_cap: Some(30), ..base },
            _ => Profile { fps_cap: Some(60), low_graphics: Some(false), mute_on_launch: Some(false), ..base },
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[ts(export, rename = "BenchLimit")]
pub enum Limit {
    Frames,
    Ram,
    Cpu,
    Gpu,
    Join,
    Accounts,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BenchPhase")]
pub enum Phase {
    #[default]
    Idle,
    Baseline,
    Launching,
    Settling,
    Measuring,
    Holding,
    Uploading,
    Done,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BenchStep")]
pub struct Step {
    pub n: u32,
    pub fps: f64,
    pub passed: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BenchResult")]
pub struct Outcome {
    pub preset: Preset,
    pub n: u32,
    pub more: bool,
    pub limit: Limit,
    pub steps: Vec<Step>,
    pub stability: Option<u32>,
    pub battery: bool,
    pub uploaded: bool,
    #[ts(optional)]
    pub run_id: Option<String>,
    #[ts(optional)]
    pub verdict: Option<api::Verdict>,
    #[ts(optional)]
    pub upload_error: Option<String>,
    pub at: i64,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BenchStatus")]
pub struct Status {
    pub running: bool,
    pub phase: Phase,
    #[ts(optional)]
    pub preset: Option<Preset>,
    pub clients: u32,
    pub planned: u32,
    #[ts(optional)]
    pub error: Option<String>,
    #[ts(optional)]
    pub last: Option<Outcome>,
}

#[derive(Deserialize, TS, Clone, Debug)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BenchRequest")]
pub struct Request {
    pub preset: Preset,
    pub upload: bool,
    #[ts(optional)]
    pub max_clients: Option<u32>,
    #[ts(optional)]
    pub accounts: Option<Vec<i64>>,
}

struct Overlay {
    place_id: i64,
    preset: Preset,
    main_account: Option<i64>,
}

static OVERLAY: Mutex<Option<Overlay>> = Mutex::new(None);

fn overlay() -> std::sync::MutexGuard<'static, Option<Overlay>> {
    OVERLAY.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn rule_for(place_id: Option<i64>, account_id: i64) -> Option<Profile> {
    let o = overlay();
    let o = o.as_ref().filter(|o| Some(o.place_id) == place_id)?;
    Some(o.preset.profile(o.main_account == Some(account_id)))
}

pub(crate) fn set_overlay(place_id: i64, preset: Preset, main_account: Option<i64>) {
    *overlay() = Some(Overlay { place_id, preset, main_account });
}

pub(crate) fn clear_overlay() {
    *overlay() = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_carry_their_launch_settings() {
        let p = Preset::P.profile(false);
        assert_eq!((p.fps_cap, p.minimize_on_launch, p.low_graphics), (Some(10), Some(true), Some(true)));
        let w = Preset::W.profile(false);
        assert_eq!((w.fps_cap, w.tiny_on_launch, w.micro_width, w.micro_height), (Some(15), Some(true), Some(240), Some(180)));
        assert_eq!(Preset::A.profile(false).minimize_on_launch, Some(false));
        let main = Preset::M.profile(true);
        assert_eq!((main.fps_cap, main.low_graphics, main.minimize_on_launch), (Some(60), Some(false), Some(false)));
        assert_eq!(Preset::M.profile(false), Preset::P.profile(false));
    }

    #[test]
    fn the_overlay_only_touches_the_lab() {
        set_overlay(42, Preset::M, Some(7));
        assert_eq!(rule_for(Some(41), 7), None);
        assert_eq!(rule_for(Some(42), 7).and_then(|p| p.fps_cap), Some(60));
        assert_eq!(rule_for(Some(42), 8).and_then(|p| p.fps_cap), Some(10));
        clear_overlay();
        assert_eq!(rule_for(Some(42), 7), None);
    }

    #[test]
    fn every_preset_profile_passes_the_settings_check() {
        let v = crate::model::Settings::default();
        for preset in [Preset::P, Preset::W, Preset::A, Preset::M] {
            for main in [false, true] {
                crate::performance::check(&preset.profile(main), &v).unwrap();
            }
        }
    }
}
