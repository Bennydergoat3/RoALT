use std::sync::Mutex;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use url::Url;

const AUTHORIZE: &str = "https://apis.roblox.com/oauth/v1/authorize";
pub const REDIRECT: &str = "roalt://qa/callback";
const PENDING_FOR_MS: i64 = 10 * 60 * 1000;

#[derive(Debug, PartialEq)]
struct Pending {
    state: String,
    verifier: String,
    nonce: String,
    at: i64,
}

#[derive(Debug, PartialEq)]
pub enum Callback {
    Code { code: String, verifier: String, nonce: String },
    Cancelled,
    Ignored,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

fn random() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("the OS has randomness");
    URL_SAFE_NO_PAD.encode(b)
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn authorize_url(client_id: &str, p: &Pending) -> String {
    let mut u = Url::parse(AUTHORIZE).expect("AUTHORIZE is a URL");
    u.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", REDIRECT)
        .append_pair("scope", "openid profile")
        .append_pair("response_type", "code")
        .append_pair("code_challenge", &challenge(&p.verifier))
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &p.state)
        .append_pair("nonce", &p.nonce);
    u.into()
}

pub fn begin(client_id: &str, now: i64) -> String {
    let p = Pending { state: random(), verifier: random(), nonce: random(), at: now };
    let url = authorize_url(client_id, &p);
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
    url
}

pub fn is_callback(link: &str) -> bool {
    Url::parse(link).is_ok_and(|u| u.scheme() == "roalt" && u.host_str() == Some("qa") && u.path() == "/callback")
}

fn answer(pending: &mut Option<Pending>, link: &str, now: i64) -> Callback {
    let Some(u) = Url::parse(link).ok().filter(|_| is_callback(link)) else { return Callback::Ignored };
    let q = |k: &str| u.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
    let started = pending.as_ref().is_some_and(|p| now - p.at < PENDING_FOR_MS && q("state").as_deref() == Some(p.state.as_str()));
    if !started {
        log::info!("QA sign-in: ignored a callback RoALT didn't start or that came too late");
        return Callback::Ignored;
    }
    let p = pending.take().expect("started means pending");
    match (q("code"), q("error")) {
        (Some(code), None) if !code.is_empty() => Callback::Code { code, verifier: p.verifier, nonce: p.nonce },
        (_, error) => {
            log::info!("QA sign-in: Roblox answered {}", error.as_deref().unwrap_or("without a code"));
            Callback::Cancelled
        }
    }
}

pub fn finish(link: &str, now: i64) -> Callback {
    answer(&mut PENDING.lock().unwrap_or_else(|e| e.into_inner()), link, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc_7636() {
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let v = random();
        assert_eq!(v.len(), 43, "a 256-bit verifier");
        assert_ne!(v, random());
    }

    #[test]
    fn the_authorize_link_carries_pkce_state_and_nonce() {
        let p = Pending { state: "s1".into(), verifier: "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into(), nonce: "n1".into(), at: 0 };
        let u = Url::parse(&authorize_url("123", &p)).unwrap();
        assert_eq!(u.host_str(), Some("apis.roblox.com"));
        let q: Vec<(String, String)> = u.query_pairs().into_owned().collect();
        let get = |k: &str| q.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("client_id"), Some("123"));
        assert_eq!(get("redirect_uri"), Some("roalt://qa/callback"));
        assert_eq!(get("scope"), Some("openid profile"));
        assert_eq!(get("code_challenge"), Some("E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
        assert_eq!(get("code_challenge_method"), Some("S256"));
        assert_eq!((get("state"), get("nonce")), (Some("s1"), Some("n1")));
        assert_eq!(get("code_verifier"), None, "the verifier never leaves the PC");
    }

    fn pending(at: i64) -> Option<Pending> {
        Some(Pending { state: "abc".into(), verifier: "ver".into(), nonce: "non".into(), at })
    }

    #[test]
    fn a_callback_counts_only_for_the_flow_roalt_started() {
        let now = 1_000_000;
        let mut p = pending(now);
        assert_eq!(answer(&mut p, "roalt://qa/callback?code=c0de&state=evil", now), Callback::Ignored, "wrong state");
        assert_eq!(answer(&mut p, "roalt://qa/callback?code=c0de", now), Callback::Ignored, "no state");
        assert_eq!(answer(&mut p, "roalt://place/1?code=c0de&state=abc", now), Callback::Ignored, "other link");
        assert_eq!(answer(&mut p, "roalt://qa/other?code=c0de&state=abc", now), Callback::Ignored, "other path");
        assert!(p.is_some(), "stray links leave the real flow waiting");
        assert_eq!(
            answer(&mut p, "roalt://qa/callback?code=c0de&state=abc", now + 1),
            Callback::Code { code: "c0de".into(), verifier: "ver".into(), nonce: "non".into() }
        );
        assert_eq!(answer(&mut p, "roalt://qa/callback?code=c0de&state=abc", now + 2), Callback::Ignored, "used once");

        let mut late = pending(now);
        assert_eq!(answer(&mut late, "roalt://qa/callback?code=c0de&state=abc", now + PENDING_FOR_MS), Callback::Ignored);
        let mut none = None;
        assert_eq!(answer(&mut none, "roalt://qa/callback?code=c0de&state=abc", now), Callback::Ignored, "RoALT restarted mid-flow");
    }

    #[test]
    fn a_denied_or_empty_answer_is_cancelled() {
        for link in ["roalt://qa/callback?error=access_denied&state=abc", "roalt://qa/callback?state=abc", "roalt://qa/callback?code=&state=abc"] {
            let mut p = pending(0);
            assert_eq!(answer(&mut p, link, 1), Callback::Cancelled, "{link}");
            assert!(p.is_none());
        }
    }

    #[test]
    fn spots_the_callback_link() {
        assert!(is_callback("roalt://qa/callback?code=1&state=2"));
        assert!(is_callback("ROALT://qa/callback"));
        assert!(!is_callback("roalt://qa/callbackx"));
        assert!(!is_callback("roalt://place/1"));
        assert!(!is_callback("roblox://qa/callback"));
    }
}
