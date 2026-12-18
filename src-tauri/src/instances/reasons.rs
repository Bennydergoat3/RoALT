use serde::Serialize;
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Rejoin,
    BackOff,
    ToPlace,
    Never,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Fix {
    AntiAfk,
    StartPlace,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReasonAdvice {
    pub what: String,
    pub todo: String,
    pub fix: Option<Fix>,
}

struct Entry {
    policy: Policy,
    same_server_ok: bool,
    outage: bool,
    fix: Option<Fix>,
    what: String,
    todo: String,
}

pub const STUCK: &str = "stuck: Roblox says it isn't in a server";

pub const AGE_CHECKS: bool = cfg!(test);

const AGE_MARKERS: [&str; 9] = [" age restricted ", " age gated ", " age check", " age verif", " age group", " your age ", " under 13 ", " 17+ ", " 18+ "];

fn age_limited(reason: &str) -> bool {
    let lower = reason.to_lowercase();
    let words = format!(" {} ", lower.split(|c: char| !c.is_alphanumeric() && c != '+').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    AGE_MARKERS.iter().any(|m| words.contains(m))
}

const ELSEWHERE: [&str; 2] = ["joined a game from another device", "launched experience from different device"];

fn signed_in_elsewhere(reason: &str) -> bool {
    let lower = reason.to_lowercase();
    ELSEWHERE.iter().any(|m| lower.contains(m))
}

fn entry_of(reason: &str) -> Option<Entry> {
    if reason == STUCK {
        return Some(Entry {
            policy: Policy::Rejoin,
            same_server_ok: false,
            outage: false,
            fix: None,
            what: tr!("stuck out of a server"),
            todo: tr!("The client sat quiet while Roblox said this account wasn't in a server, so RoALT counted it as a disconnect. Auto-rejoin joins again."),
        });
    }
    if AGE_CHECKS && age_limited(reason) {
        return Some(Entry {
            policy: Policy::Never,
            same_server_ok: false,
            outage: false,
            fix: None,
            what: tr!("this account's age group can't join this game"),
            todo: tr!("The game only lets in players of certain ages or with an age check, and this account doesn't qualify, so auto-rejoin leaves it. Play this game on an account that can join."),
        });
    }
    if signed_in_elsewhere(reason) {
        return entry(273);
    }
    code_of(reason).and_then(entry)
}

pub fn code_of(reason: &str) -> Option<u32> {
    let r = reason.trim();
    let r = r.rsplit_once(" (").filter(|(_, tail)| tail.ends_with(')')).map_or(r, |(head, _)| head);
    r.rsplit(' ').next().and_then(|c| c.parse().ok())
}

fn entry(code: u32) -> Option<Entry> {
    use Policy::*;
    let (policy, same_server_ok, outage, fix, what, todo) = match code {
        17 | 279 => (BackOff, true, true, None, tr!("failed to connect"), tr!("Roblox couldn't reach the server. Auto-rejoin waits longer before it tries again. If it keeps happening, check your internet connection or VPN.")),
        260 | 261 | 262 | 266 | 277 => (Rejoin, true, true, None, tr!("connection lost"), tr!("The connection to the server dropped. Auto-rejoin joins again. If it happens often, check your internet connection or VPN.")),
        264 | 273 => (Never, false, false, None, tr!("signed in elsewhere"), tr!("This account joined a game from another device or client, so auto-rejoin leaves it. Don't play one account in two places at once.")),
        267 => (Rejoin, false, false, None, tr!("kicked by the game"), tr!("The game removed this account, for example with a kick or its own ban. Auto-rejoin joins again. If it keeps happening, check the game's rules.")),
        268 => (BackOff, false, false, None, tr!("unexpected client behaviour"), tr!("Roblox flagged the client. Auto-rejoin waits longer before it joins again. Close any tool that changes the Roblox client.")),
        271 | 274 | 288 => (ToPlace, false, false, None, tr!("the server shut down"), tr!("The server closed. Auto-rejoin joins the game on another server.")),
        275 => (ToPlace, false, false, None, tr!("Roblox maintenance"), tr!("Roblox shut the server down for maintenance. Auto-rejoin joins the game on another server.")),
        278 => (Rejoin, true, false, Some(Fix::AntiAfk), tr!("idle for 20 minutes"), tr!("Roblox removes players who are idle for 20 minutes. Turn on anti-AFK so RoALT keeps this client active.")),
        280 => (Rejoin, true, false, None, tr!("outdated Roblox version"), tr!("Roblox released an update. Auto-rejoin waits for it to install, then joins again.")),
        285 => (Never, false, false, None, tr!("left the game"), tr!("The player left the game, so auto-rejoin leaves it.")),
        524 => (ToPlace, false, false, Some(Fix::StartPlace), tr!("not allowed to join"), tr!("This server doesn't let this account in, for example a private server or an age limit. Join the game's public servers instead.")),
        529 => (BackOff, true, true, None, tr!("a Roblox service problem"), tr!("Roblox's servers have a problem. Auto-rejoin waits longer before it tries again. If it lasts, check status.roblox.com.")),
        600 => (Never, false, false, None, tr!("banned from this experience"), tr!("The game banned this account, so auto-rejoin leaves it. Check the game's rules or its appeal page.")),
        610 => (ToPlace, false, false, None, tr!("couldn't join the server"), tr!("That server couldn't be joined. Auto-rejoin joins the game on another server.")),
        769..=772 => (ToPlace, false, false, None, tr!("teleport failed"), tr!("A teleport to another server failed. Auto-rejoin joins the game again.")),
        773 => (ToPlace, false, false, None, tr!("teleport failed"), tr!("Another client changed this one's sign-in during a teleport. Auto-rejoin joins the game again. Keep \"Protect each client's sign-in\" on in Settings.")),
        _ => return None,
    };
    Some(Entry { policy, same_server_ok, outage, fix, what, todo })
}

pub fn policy(reason: Option<&str>) -> Policy {
    reason.and_then(entry_of).map_or(Policy::Rejoin, |e| e.policy)
}

pub fn same_server_ok(reason: Option<&str>) -> bool {
    reason.and_then(entry_of).is_none_or(|e| e.same_server_ok)
}

pub fn outage(reason: Option<&str>) -> bool {
    let Some(r) = reason else { return true };
    match entry_of(r) {
        Some(e) => e.outage,
        None => code_of(r).is_none() && {
            let r = r.to_ascii_lowercase();
            r.contains("lost connection") && !r.contains("kick")
        },
    }
}

pub fn advice(reason: &str) -> Option<ReasonAdvice> {
    entry_of(reason).map(|e| ReasonAdvice { what: e.what, todo: e.todo, fix: e.fix })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODES: [u32; 27] = [17, 279, 260, 261, 262, 266, 277, 264, 273, 267, 268, 271, 274, 288, 275, 278, 280, 285, 524, 529, 600, 610, 769, 770, 771, 772, 773];

    #[test]
    fn every_code_says_what_and_what_to_do() {
        for code in CODES {
            let e = entry(code).unwrap_or_else(|| panic!("{code}"));
            assert!(!e.what.is_empty() && !e.todo.is_empty(), "{code}");
            assert_eq!(e.what, e.what.trim(), "{code}");
        }
        assert!(entry(999).is_none());
    }

    #[test]
    fn reads_the_code_at_the_end_of_the_line() {
        assert_eq!(code_of("Sending disconnect with reason: 278"), Some(278));
        assert_eq!(code_of("Connection closed by server for reason: RCC: 288 (DisconnectServerShutdown)"), Some(288));
        assert_eq!(code_of("Lost connection with reason : You have been kicked from the game"), None);
        assert_eq!(code_of("Disconnected from game, please reconnect (no code)"), None);
    }

    #[test]
    fn policies() {
        assert_eq!(policy(None), Policy::Rejoin);
        assert_eq!(policy(Some("Lost connection with reason : 999")), Policy::Rejoin);
        assert_eq!(policy(Some("Sending disconnect with reason: 288")), Policy::ToPlace);
        assert_eq!(policy(Some("Sending disconnect with reason: 600")), Policy::Never);
        assert_eq!(policy(Some("Sending disconnect with reason: 529")), Policy::BackOff);
        assert_eq!(policy(Some("Sending disconnect with reason: 267")), Policy::Rejoin);
        assert_eq!(advice("Sending disconnect with reason: 278").and_then(|a| a.fix), Some(Fix::AntiAfk));
        assert!(advice("Connection closed by *server*").is_none());
    }

    #[test]
    fn outages_are_connection_trouble_not_kicks_or_shutdowns() {
        for code in [17, 279, 260, 277, 529] {
            assert!(outage(Some(&format!("Sending disconnect with reason: {code}"))), "{code}");
        }
        for code in [267, 268, 288, 278, 600] {
            assert!(!outage(Some(&format!("Sending disconnect with reason: {code}"))), "{code}");
        }
        assert!(outage(None));
        assert!(outage(Some("Lost connection with reason : Lost connection to the game server, please reconnect")));
        assert!(!outage(Some("Lost connection with reason : You have been kicked from the game")));
        assert!(!outage(Some("Connection closed by server")));
        assert!(!outage(Some("Time to disconnect replication data: 0.1")));
    }

    #[test]
    fn a_stuck_client_gets_its_own_words() {
        let a = advice(STUCK).unwrap();
        assert!(!a.what.is_empty() && !a.todo.is_empty() && a.fix.is_none());
        assert_eq!(policy(Some(STUCK)), Policy::Rejoin);
        assert!(!same_server_ok(Some(STUCK)));
        assert!(!outage(Some(STUCK)));
        assert_eq!(code_of(STUCK), None);
    }

    #[test]
    fn an_age_limit_is_never_rejoined() {
        for line in [
            "Lost connection with reason : This experience is age-restricted",
            "Sending disconnect with reason: You must be 17+ and complete an age check to join this experience (524)",
            "Disconnected: Your age group can't join this experience",
            "Kicked: Players under 13 can't join",
        ] {
            assert_eq!(policy(Some(line)), Policy::Never, "{line}");
            assert!(!outage(Some(line)) && !same_server_ok(Some(line)), "{line}");
            assert!(advice(line).is_some_and(|a| !a.what.is_empty() && !a.todo.is_empty() && a.fix.is_none()), "{line}");
        }
        for line in ["Sending disconnect with reason: 524", "Lost connection with reason : You have been kicked from the game", "message check failed", "Homepage group 17 closed"] {
            assert!(!age_limited(line), "{line}");
        }
        assert_eq!(policy(Some("Sending disconnect with reason: 524")), Policy::ToPlace);
    }

    #[test]
    fn the_another_device_kick_is_never_rejoined() {
        for line in [
            "Client has been disconnected with reason: This game has been disconnected because you have joined a game from another device",
            "Client has been disconnected with reason: You have JOINED A GAME FROM ANOTHER DEVICE (273)",
            "Lost connection with reason : Same account launched experience from different device. Reconnect if you prefer to use this device.",
        ] {
            assert_eq!(policy(Some(line)), Policy::Never, "{line}");
            assert!(!same_server_ok(Some(line)) && !outage(Some(line)), "{line}");
            assert_eq!(advice(line).map(|a| a.what), entry(273).map(|e| e.what), "{line}");
        }
        for line in ["Lost connection with reason : You have been kicked from the game", "Client has been disconnected with reason: Disconnected from game, please reconnect"] {
            assert_eq!(policy(Some(line)), Policy::Rejoin, "{line}");
        }
    }

    #[test]
    fn same_server_only_after_connection_trouble() {
        assert!(same_server_ok(None));
        assert!(same_server_ok(Some("Sending disconnect with reason: 277")));
        assert!(same_server_ok(Some("Sending disconnect with reason: 999")));
        for code in [267, 268, 288, 600, 773] {
            assert!(!same_server_ok(Some(&format!("Sending disconnect with reason: {code}"))), "{code}");
        }
    }
}
