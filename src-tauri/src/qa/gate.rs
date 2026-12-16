use std::error::Error;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use reqwest::header::AUTHORIZATION;
use reqwest::{Client, RequestBuilder, Response};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::model::{Feature, QaUser};

const DIRECT: &str = "https://roalt-qa.roalt-counterlive.workers.dev";
const BACKUP: &str = "https://qa.roalt.dev";
const ROUTES: [&str; 2] = [DIRECT, BACKUP];
const CONNECT_WAIT: Duration = Duration::from_secs(5);
const STALL_WAIT: Duration = Duration::from_secs(20);
const GATEWAY_BROKEN: u16 = 504;
const MAX_JSON: u64 = 64_000;
const MAX_SIG: u64 = 4_096;
pub const MAX_INSTALLER: u64 = 200_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    Ended,
    NotQa,
    BadCode,
    CodeMissing,
    CodeExpired,
    Busy,
    Gone,
    Mismatch,
    Roblox,
    Down,
    Unreachable,
}

static FIRST_ROUTE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Repeat {
    Safe,
    Once,
}

#[derive(Debug, PartialEq, Eq)]
enum Miss {
    NotSent,
    MaybeHandled,
    Answered(Fail),
}

#[derive(Deserialize)]
pub struct Login {
    pub token: String,
    pub user: QaUser,
}

#[derive(Deserialize)]
pub struct CodeStart {
    pub ticket: String,
    pub code: String,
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
        409 => Fail::CodeMissing,
        410 => Fail::CodeExpired,
        429 => Fail::Busy,
        502 => Fail::Roblox,
        _ => Fail::Down,
    }
}

fn cause(e: reqwest::Error) -> String {
    let e = e.without_url();
    let mut out = e.to_string();
    let mut next = e.source();
    while let Some(s) = next {
        out.push_str(": ");
        out.push_str(&s.to_string());
        next = s.source();
    }
    out
}

fn broken(route: &str, path: &str, e: reqwest::Error) -> Miss {
    let miss = if e.is_connect() { Miss::NotSent } else { Miss::MaybeHandled };
    log::info!("QA server {path} via {}: no answer: {}", route_name(route), cause(e));
    miss
}

fn route_name(route: &str) -> &'static str {
    if route == BACKUP { "backup" } else { "direct" }
}

async fn fetch(req: RequestBuilder, route: &str, path: &str, max: u64) -> Result<Vec<u8>, Miss> {
    crate::http::note(route, Feature::Qa);
    let resp = req.send().await.map_err(|e| broken(route, path, e))?;
    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        log::info!("QA server {path} via {}: answered HTTP {status}", route_name(route));
        return Err(if status == GATEWAY_BROKEN { Miss::MaybeHandled } else { Miss::Answered(fail_of(status)) });
    }
    read(resp, route, path, max).await
}

async fn read(mut resp: Response, route: &str, path: &str, max: u64) -> Result<Vec<u8>, Miss> {
    if resp.content_length().is_some_and(|n| n > max) {
        return Err(Miss::Answered(Fail::Mismatch));
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| broken(route, path, e))? {
        if (out.len() + chunk.len()) as u64 > max {
            return Err(Miss::Answered(Fail::Mismatch));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

async fn over_routes<T, F: Future<Output = Result<T, Miss>>>(routes: [&'static str; 2], first: &AtomicUsize, repeat: Repeat, attempt: impl Fn(&'static str) -> F) -> Result<T, Fail> {
    let start = first.load(Ordering::Relaxed);
    for i in [start, 1 - start] {
        match attempt(routes[i]).await {
            Ok(v) => {
                first.store(i, Ordering::Relaxed);
                return Ok(v);
            }
            Err(Miss::Answered(f)) => {
                first.store(i, Ordering::Relaxed);
                return Err(f);
            }
            Err(Miss::MaybeHandled) if repeat == Repeat::Once => {
                first.store(1 - i, Ordering::Relaxed);
                return Err(Fail::Unreachable);
            }
            Err(_) => {}
        }
    }
    Err(Fail::Unreachable)
}

fn client() -> Result<Client, Fail> {
    crate::http::builder().connect_timeout(CONNECT_WAIT).read_timeout(STALL_WAIT).build().map_err(|e| {
        log::warn!("QA server: http client unavailable: {e}");
        Fail::Down
    })
}

async fn call(repeat: Repeat, path: &str, max: u64, request: impl Fn(&Client, String) -> RequestBuilder) -> Result<Vec<u8>, Fail> {
    let c = client()?;
    over_routes(ROUTES, &FIRST_ROUTE, repeat, |route| fetch(request(&c, format!("{route}/v1/{path}")), route, path, max)).await
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, Fail> {
    serde_json::from_slice(body).map_err(|e| {
        log::info!("QA server: unreadable answer: {e}");
        Fail::Down
    })
}

pub async fn login(code: &str, verifier: &str, nonce: &str, install: &str) -> Result<Login, Fail> {
    let body = json!({ "code": code, "verifier": verifier, "nonce": nonce, "install": install });
    parse(&call(Repeat::Once, "login", MAX_JSON, |c, url| c.post(url).json(&body)).await?)
}

pub async fn start_code(user: i64, install: &str) -> Result<CodeStart, Fail> {
    let body = json!({ "user": user.to_string(), "install": install });
    parse(&call(Repeat::Safe, "code", MAX_JSON, |c, url| c.post(url).json(&body)).await?)
}

pub async fn login_with_code(ticket: &str) -> Result<Login, Fail> {
    let body = json!({ "ticket": ticket });
    parse(&call(Repeat::Once, "code/login", MAX_JSON, |c, url| c.post(url).json(&body)).await?)
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

pub async fn status(token: &str) -> Result<Status, Fail> {
    parse(&call(Repeat::Safe, "status", MAX_JSON, |c, url| c.get(url).header(AUTHORIZATION, bearer(token))).await?)
}

pub async fn logout(token: &str) {
    let _ = call(Repeat::Safe, "logout", MAX_JSON, |c, url| c.post(url).header(AUTHORIZATION, bearer(token))).await;
}

pub fn matches(bytes: &[u8], b: &Build) -> bool {
    bytes.len() as u64 == b.size && hex::encode(Sha256::digest(bytes)) == b.sha256
}

pub async fn download(token: &str, b: &Build, name: &str) -> Result<(Vec<u8>, Vec<u8>), Fail> {
    let file = async |file: String, wait: u64, max: u64| {
        call(Repeat::Safe, &format!("download/{file}"), max, |c, url| c.get(url).header(AUTHORIZATION, bearer(token)).timeout(Duration::from_secs(wait))).await
    };
    let sig = file(format!("{name}.sig"), 30, MAX_SIG).await?;
    let sig = STANDARD.decode(String::from_utf8_lossy(&sig).trim()).ok().filter(|s| s.len() == 64).ok_or(Fail::Mismatch)?;
    let bytes = file(name.to_owned(), 600, b.size.min(MAX_INSTALLER)).await?;
    if !matches(&bytes, b) {
        log::warn!("QA build {} doesn't match the size or SHA-256 the QA server listed", b.version);
        return Err(Fail::Mismatch);
    }
    Ok((bytes, sig))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::time::Instant;

    use super::*;

    const A: &str = "https://a.test";
    const B: &str = "https://b.test";

    async fn tried(first: &AtomicUsize, repeat: Repeat, a: Result<u8, Miss>, b: Result<u8, Miss>) -> (Result<u8, Fail>, Vec<&'static str>) {
        let seen = RefCell::new(Vec::new());
        let answers = RefCell::new([Some(a), Some(b)]);
        let got = over_routes([A, B], first, repeat, |route| {
            seen.borrow_mut().push(route);
            let answer = answers.borrow_mut()[usize::from(route == B)].take().expect("each route is tried once at most");
            async move { answer }
        })
        .await;
        (got, seen.into_inner())
    }

    #[tokio::test]
    async fn a_broken_route_falls_back_and_the_working_one_is_remembered() {
        let first = AtomicUsize::new(0);
        assert_eq!(tried(&first, Repeat::Once, Err(Miss::NotSent), Ok(2)).await, (Ok(2), vec![A, B]));
        assert_eq!(tried(&first, Repeat::Safe, Ok(1), Ok(2)).await, (Ok(2), vec![B]), "the backup goes first now");
        assert_eq!(tried(&first, Repeat::Safe, Ok(1), Err(Miss::MaybeHandled)).await, (Ok(1), vec![B, A]));
        assert_eq!(first.load(Ordering::Relaxed), 0);
        assert_eq!(tried(&first, Repeat::Safe, Err(Miss::NotSent), Err(Miss::NotSent)).await, (Err(Fail::Unreachable), vec![A, B]));
    }

    #[tokio::test]
    async fn an_answer_is_final_and_a_one_time_request_is_not_sent_twice() {
        let first = AtomicUsize::new(0);
        for f in [Fail::NotQa, Fail::Busy, Fail::Roblox, Fail::Down, Fail::Mismatch] {
            assert_eq!(tried(&first, Repeat::Safe, Err(Miss::Answered(f)), Ok(2)).await, (Err(f), vec![A]));
        }
        assert_eq!(tried(&first, Repeat::Once, Err(Miss::MaybeHandled), Ok(2)).await, (Err(Fail::Unreachable), vec![A]));
        assert_eq!(tried(&first, Repeat::Once, Ok(1), Ok(2)).await, (Ok(2), vec![B]), "the next press takes the other route");
    }

    #[tokio::test]
    async fn refused_and_silent_connections_count_as_not_sent() {
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let c = client().unwrap();
        for at in [closed, silent.local_addr().unwrap()] {
            let began = Instant::now();
            let e = c.get(format!("https://{at}/v1/status")).send().await.unwrap_err();
            assert!(e.is_connect(), "{at}: {e:?}");
            assert!(began.elapsed() < CONNECT_WAIT + Duration::from_secs(2));
            let why = cause(e);
            assert!(!why.contains("https://") && why.len() > "error sending request".len(), "{why}");
        }
    }

    #[tokio::test]
    #[ignore]
    async fn backup_route_live() {
        let c = client().unwrap();
        let began = Instant::now();
        let got = over_routes(["https://127.0.0.1:9", BACKUP], &AtomicUsize::new(0), Repeat::Safe, |route| {
            fetch(c.get(format!("{route}/v1/status")).header(AUTHORIZATION, bearer("bad")), route, "status", MAX_JSON)
        })
        .await;
        println!("{got:?} in {:?}", began.elapsed());
        assert_eq!(got, Err(Fail::Ended));
        assert!(began.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn statuses_map_to_what_the_app_does() {
        assert_eq!([400, 401, 403, 404, 409, 410, 429, 500, 502, 503].map(fail_of), [Fail::BadCode, Fail::Ended, Fail::NotQa, Fail::Gone, Fail::CodeMissing, Fail::CodeExpired, Fail::Busy, Fail::Down, Fail::Roblox, Fail::Down]);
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
        let c: CodeStart = parse(br#"{"ticket":"t","code":"apple river cloud maple stone","user":{"id":"1","name":"n"}}"#).unwrap();
        assert_eq!((c.ticket.as_str(), c.code.as_str(), c.user.id.as_str()), ("t", "apple river cloud maple stone", "1"));
        assert!(parse::<Status>(b"<html>").is_err());
    }
}
