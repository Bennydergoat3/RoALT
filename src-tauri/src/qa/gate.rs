use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use reqwest::header::AUTHORIZATION;
use reqwest::{RequestBuilder, Response};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::model::{Feature, QaUser};

const GATE: &str = "https://roalt-qa.roalt-counterlive.workers.dev";
const MAX_JSON: u64 = 64_000;
const MAX_SIG: u64 = 4_096;
pub const MAX_INSTALLER: u64 = 200_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    Ended,
    NotQa,
    BadCode,
    Busy,
    Gone,
    Mismatch,
    Down,
}

#[derive(Deserialize)]
pub struct Login {
    pub token: String,
    pub user: QaUser,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Build {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
pub struct Status {
    pub lease: String,
    pub latest: Option<Build>,
}

fn fail_of(status: u16) -> Fail {
    match status {
        400 => Fail::BadCode,
        401 => Fail::Ended,
        403 => Fail::NotQa,
        404 => Fail::Gone,
        429 => Fail::Busy,
        _ => Fail::Down,
    }
}

async fn send(req: RequestBuilder, path: &str) -> Result<Response, Fail> {
    crate::http::note(GATE, Feature::Qa);
    let resp = req.send().await.map_err(|e| {
        log::info!("QA server {path}: unreachable: {}", e.without_url());
        Fail::Down
    })?;
    let status = resp.status().as_u16();
    if resp.status().is_success() {
        return Ok(resp);
    }
    log::info!("QA server {path}: answered HTTP {status}");
    Err(fail_of(status))
}

async fn read(mut resp: Response, max: u64) -> Result<Vec<u8>, Fail> {
    if resp.content_length().is_some_and(|n| n > max) {
        return Err(Fail::Mismatch);
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        log::info!("QA server: cut off: {}", e.without_url());
        Fail::Down
    })? {
        if (out.len() + chunk.len()) as u64 > max {
            return Err(Fail::Mismatch);
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn client() -> Result<reqwest::Client, Fail> {
    crate::http::client("QA server").ok_or(Fail::Down)
}

fn parse<T: for<'a> Deserialize<'a>>(body: &[u8]) -> Result<T, Fail> {
    serde_json::from_slice(body).map_err(|e| {
        log::info!("QA server: unreadable answer: {e}");
        Fail::Down
    })
}

pub async fn login(code: &str, verifier: &str, nonce: &str, install: &str) -> Result<Login, Fail> {
    let req = client()?.post(format!("{GATE}/v1/login")).json(&json!({ "code": code, "verifier": verifier, "nonce": nonce, "install": install }));
    parse(&read(send(req, "login").await?, MAX_JSON).await?)
}

pub async fn status(token: &str) -> Result<Status, Fail> {
    let req = client()?.get(format!("{GATE}/v1/status")).header(AUTHORIZATION, format!("Bearer {token}"));
    parse(&read(send(req, "status").await?, MAX_JSON).await?)
}

pub async fn logout(token: &str) {
    if let Ok(c) = client() {
        let _ = send(c.post(format!("{GATE}/v1/logout")).header(AUTHORIZATION, format!("Bearer {token}")), "logout").await;
    }
}

pub fn matches(bytes: &[u8], b: &Build) -> bool {
    bytes.len() as u64 == b.size && hex::encode(Sha256::digest(bytes)) == b.sha256
}

pub async fn download(token: &str, b: &Build, name: &str) -> Result<(Vec<u8>, Vec<u8>), Fail> {
    let c = client()?;
    let get = |file: String, wait: u64| c.get(format!("{GATE}/v1/download/{file}")).header(AUTHORIZATION, format!("Bearer {token}")).timeout(Duration::from_secs(wait));
    let sig = read(send(get(format!("{name}.sig"), 30), "download").await?, MAX_SIG).await?;
    let sig = STANDARD.decode(String::from_utf8_lossy(&sig).trim()).ok().filter(|s| s.len() == 64).ok_or(Fail::Mismatch)?;
    let bytes = read(send(get(name.to_owned(), 600), "download").await?, b.size.min(MAX_INSTALLER)).await?;
    if !matches(&bytes, b) {
        log::warn!("QA build {} doesn't match the size or SHA-256 the QA server listed", b.version);
        return Err(Fail::Mismatch);
    }
    Ok((bytes, sig))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_map_to_what_the_app_does() {
        assert_eq!([400, 401, 403, 404, 429, 500, 503].map(fail_of), [Fail::BadCode, Fail::Ended, Fail::NotQa, Fail::Gone, Fail::Busy, Fail::Down, Fail::Down]);
    }

    #[test]
    fn a_download_must_match_the_listing() {
        let b = Build { version: "1.8.0-qa.1".into(), notes: String::new(), size: 3, sha256: hex::encode(Sha256::digest(b"abc")) };
        assert!(matches(b"abc", &b));
        assert!(!matches(b"abd", &b), "other bytes");
        assert!(!matches(b"abcd", &b), "other size");
    }

    #[test]
    fn reads_the_servers_answers() {
        let s: Status = parse(br#"{"lease":"a.b","latest":{"version":"1.8.0-qa.2","notes":"try X","size":10,"sha256":"00"}}"#).unwrap();
        assert_eq!(s.lease, "a.b");
        assert_eq!(s.latest.unwrap().version, "1.8.0-qa.2");
        let none: Status = parse(br#"{"lease":"a.b","latest":null}"#).unwrap();
        assert!(none.latest.is_none());
        let l: Login = parse(br#"{"token":"t","user":{"id":"4864506063","name":"owner"}}"#).unwrap();
        assert_eq!((l.token.as_str(), l.user.id.as_str()), ("t", "4864506063"));
        assert!(parse::<Status>(b"<html>").is_err());
    }
}
