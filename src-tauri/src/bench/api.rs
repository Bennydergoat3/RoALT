use reqwest::header::AUTHORIZATION;
use reqwest::{RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::judge::Win;
use super::Preset;
use crate::model::Feature;

pub const HOST: &str = "https://roalt-bench.roalt-counterlive.workers.dev";
const MAX_JSON: usize = 512_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    Busy,
    Expired,
    Rejected,
    Down,
}

fn fail_of(status: u16) -> Fail {
    match status {
        429 => Fail::Busy,
        404 | 409 | 410 => Fail::Expired,
        400 | 401 | 413 => Fail::Rejected,
        _ => Fail::Down,
    }
}

async fn send<T: DeserializeOwned>(req: RequestBuilder, path: &str) -> Result<T, Fail> {
    crate::http::note(HOST, Feature::Bench);
    let resp: Response = req.send().await.map_err(|e| {
        log::info!("bench {path}: unreachable: {}", e.without_url());
        Fail::Down
    })?;
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        log::info!("bench {path}: answered HTTP {status}");
        return Err(fail_of(status));
    }
    let text = crate::http::text("bench", Ok(resp), MAX_JSON).await.ok_or(Fail::Down)?;
    serde_json::from_str(&text).map_err(|e| {
        log::info!("bench {path}: unreadable answer: {e}");
        Fail::Down
    })
}

fn client() -> Result<reqwest::Client, Fail> {
    crate::http::client("bench").ok_or(Fail::Down)
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    pub run_id: String,
    pub run_secret: String,
}

#[derive(Deserialize, Debug)]
pub struct Live {
    pub windows: Vec<Win>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BenchVerdict")]
pub struct Verdict {
    pub status: String,
    pub reasons: Vec<String>,
    pub settings_code: String,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BenchEstimate")]
pub struct Estimate {
    #[ts(optional)]
    #[serde(alias = "n_p25")]
    pub n_p25: Option<u32>,
    #[ts(optional)]
    #[serde(alias = "n_median")]
    pub n_median: Option<u32>,
    #[ts(optional)]
    pub samples: Option<u32>,
    #[ts(optional)]
    pub uncertainty: Option<String>,
    pub basis: String,
}

pub async fn start(preset: Preset, planned_max: u32, lab_place_id: i64) -> Result<Started, Fail> {
    let body = json!({ "preset": preset.code(), "plannedMax": planned_max, "roaltVersion": env!("CARGO_PKG_VERSION"), "labPlaceId": lab_place_id.to_string() });
    send(client()?.post(format!("{HOST}/v1/runs")).json(&body), "runs").await
}

pub async fn live(run: &Started, since_ms: i64) -> Result<Live, Fail> {
    let req = client()?.get(format!("{HOST}/v1/runs/{}/live?since={since_ms}", run.run_id)).header(AUTHORIZATION, format!("Bearer {}", run.run_secret));
    send(req, "live").await
}

pub async fn result(run: &Started, body: &Value) -> Result<Verdict, Fail> {
    let req = client()?.post(format!("{HOST}/v1/runs/{}/result", run.run_id)).header(AUTHORIZATION, format!("Bearer {}", run.run_secret)).json(body);
    send(req, "result").await
}

pub async fn delete(run_id: &str, secret: &str) -> Result<(), Fail> {
    let req = client()?.delete(format!("{HOST}/v1/runs/{run_id}")).header(AUTHORIZATION, format!("Bearer {secret}"));
    send::<Value>(req, "delete").await.map(drop)
}

pub async fn estimate(preset: Preset, specs: &crate::performance::Specs) -> Result<Estimate, Fail> {
    let gb = |mb: f64| format!("{:.1}", mb / 1024.0);
    let query = [
        ("preset", preset.code().to_owned()),
        ("cpu", specs.cpu.clone()),
        ("gpu", specs.gpu.clone().unwrap_or_default()),
        ("threads", specs.threads.to_string()),
        ("ram", gb(specs.ram_mb)),
        ("vram", gb(specs.vram_mb)),
        ("integrated", u8::from(specs.integrated).to_string()),
    ];
    let url = url::Url::parse_with_params(&format!("{HOST}/v1/estimate"), &query).map_err(|_| Fail::Rejected)?;
    send(client()?.get(url), "estimate").await
}
