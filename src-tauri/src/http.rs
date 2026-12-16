use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use reqwest::redirect::Policy;

use crate::model::{Feature, HostUse};

pub fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(concat!("RoALT/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
}

pub fn client(who: &str) -> Option<reqwest::Client> {
    builder().build().inspect_err(|e| log::warn!("{who}: http client unavailable: {e}")).ok()
}

pub async fn text(who: &str, sent: reqwest::Result<reqwest::Response>, max: usize) -> Option<String> {
    let mut resp = sent.map_err(|e| log::info!("{who}: unreachable: {}", e.without_url())).ok()?;
    if !resp.status().is_success() {
        log::info!("{who}: answered HTTP {}", resp.status().as_u16());
        return None;
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| log::info!("{who}: cut off: {}", e.without_url())).ok()? {
        if out.len() + chunk.len() > max {
            log::info!("{who}: sent more than {max} bytes");
            return None;
        }
        out.extend_from_slice(&chunk);
    }
    String::from_utf8(out).inspect_err(|_| log::info!("{who}: sent text that isn't UTF-8")).ok()
}

type Uses = BTreeMap<(String, Feature), (u32, i64)>;

static LEDGER: LazyLock<Mutex<Uses>> = LazyLock::new(Mutex::default);

fn ledger_lock() -> MutexGuard<'static, Uses> {
    LEDGER.lock().unwrap_or_else(|e| e.into_inner())
}

fn count(uses: &mut Uses, url: &str, f: Feature, at: i64) {
    let Some(host) = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)) else {
        return;
    };
    let e = uses.entry((host, f)).or_default();
    *e = (e.0.saturating_add(1), at);
}

pub fn note(url: &str, f: Feature) {
    count(&mut ledger_lock(), url, f, crate::commands::now_ms());
}

pub fn ledger() -> Vec<HostUse> {
    ledger_lock()
        .iter()
        .map(|((host, feature), (count, last_at))| HostUse { host: host.clone(), feature: *feature, count: *count, last_at: *last_at })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_host_only_and_counts_per_feature() {
        let mut uses = Uses::new();
        count(&mut uses, "https://discord.com/api/webhooks/123/s3cr3t-token?wait=true", Feature::Discord, 5);
        count(&mut uses, "https://discord.com/api/webhooks/123/other", Feature::Discord, 9);
        count(&mut uses, "https://discord.com/x", Feature::News, 7);
        count(&mut uses, "not a url", Feature::News, 8);
        count(&mut uses, "wss://relay.roalt.dev/ws?pc=1", Feature::Remote, 3);
        let got: Vec<_> = uses.into_iter().collect();
        assert_eq!(
            got,
            vec![
                (("discord.com".into(), Feature::News), (1, 7)),
                (("discord.com".into(), Feature::Discord), (2, 9)),
                (("relay.roalt.dev".into(), Feature::Remote), (1, 3)),
            ]
        );
    }
}
