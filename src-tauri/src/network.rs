use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
#[cfg(windows)]
use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
#[cfg(windows)]
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, GetAdaptersAddresses,
    GetBestInterface, IF_TYPE_PROP_VIRTUAL, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
};
#[cfg(windows)]
use windows::Win32::Networking::WinSock::AF_INET;
#[cfg(windows)]
use windows::Win32::Networking::NetworkListManager::{
    INetworkListManager, NLM_CONNECTIVITY, NLM_CONNECTIVITY_IPV4_INTERNET, NLM_CONNECTIVITY_IPV6_INTERNET,
    NLM_ENUM_NETWORK_CONNECTED, NLM_NETWORK_CATEGORY, NLM_NETWORK_CATEGORY_PUBLIC, NetworkListManager,
};
#[cfg(windows)]
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

use crate::App;
use crate::commands::notice;
use crate::model::{NetworkStatus, VaultMode};

const TICK: Duration = Duration::from_secs(10);

pub struct Network(Mutex<NetworkStatus>);

impl Network {
    pub fn new() -> Self {
        Self(Mutex::new(scan()))
    }

    pub fn get(&self) -> NetworkStatus {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn is_public(&self) -> bool {
        self.get().public
    }

    fn set(&self, n: NetworkStatus) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = n;
    }
}

#[cfg(windows)]
struct Seen {
    category: NLM_NETWORK_CATEGORY,
    connectivity: NLM_CONNECTIVITY,
}

#[cfg(windows)]
fn public_of(nets: &[Seen]) -> bool {
    let internet = NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0;
    nets.iter().any(|n| n.category == NLM_NETWORK_CATEGORY_PUBLIC && n.connectivity.0 & internet != 0)
}

#[cfg(windows)]
pub fn scan() -> NetworkStatus {
    // COM as multithreaded on the main thread breaks the window's OleInitialize (RPC_E_CHANGED_MODE).
    let read = std::thread::spawn(networks).join().unwrap_or_else(|_| {
        log::warn!("network: COM thread panicked");
        Err(windows::core::Error::empty())
    });
    match read {
        Ok(nets) => NetworkStatus { public: public_of(&nets) },
        Err(e) => {
            log::warn!("couldn't read the network category: {e}");
            NetworkStatus { public: false }
        }
    }
}

#[cfg(not(windows))]
pub fn scan() -> NetworkStatus {
    NetworkStatus { public: false }
}

#[cfg(windows)]
fn networks() -> windows::core::Result<Vec<Seen>> {
    // SAFETY: COM on this thread (S_FALSE is fine too); its objects are released on drop.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let nlm: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
        let list = nlm.GetNetworks(NLM_ENUM_NETWORK_CONNECTED)?;
        let mut out = Vec::new();
        loop {
            let mut one = [None];
            let mut got = 0;
            list.Next(&mut one, Some(&mut got))?;
            let Some(net) = one[0].take().filter(|_| got == 1) else { break };
            out.push(Seen {
                category: net.GetCategory()?,
                connectivity: net.GetConnectivity()?,
            });
        }
        Ok(out)
    }
}

pub fn blocked(s: &App) -> Option<String> {
    if !s.network.get().public || s
        .db
        .settings()
        .inspect_err(|e| log::warn!("network: settings unreadable, public networks not allowed: {e}"))
        .is_ok_and(|v| v.allow_public_networks) {
        return None;
    }
    Some(tr!(
        "You're on a public network. RoALT doesn't launch there; join a private network, or allow public \
         networks in Settings, Security."
    ))
}

pub fn spawn(app: AppHandle) {
    let started = std::thread::Builder::new().name("network".into()).spawn(move || {
        let mut was = blocked(&app.state::<App>()).is_some();
        loop {
            sleep(TICK);
            let s = app.state::<App>();
            let now = scan();
            if now != s.network.get() {
                log::info!("network: {}", if now.public { "public" } else { "not public" });
                s.network.set(now.clone());
                let _ = app.emit("app://network", now);
                s.remote.notify_network_changed();
            }
            let why = blocked(&s);
            if let (false, Some(why)) = (was, &why) {
                enforce(&app, why);
            }
            was = why.is_some();
        }
    });
    if let Err(e) = started {
        log::warn!("public-network guard not running: {e}");
    }
}

fn enforce(app: &AppHandle, why: &str) {
    let s = app.state::<App>();
    if let Some(batch) = s.bulk.current().filter(|b| !b.done)
        && let Err(e) = s.bulk.cancel(&batch.batch_id)
    {
        log::warn!("public network: could not stop batch {}: {e}", batch.batch_id);
    }
    let lock = s.vault.mode() == VaultMode::Master && !s.vault.is_locked();
    if lock {
        crate::commands::lock_vault(app);
        notice(app, true, tr!("{why} Meanwhile the vault locked.", why = why));
    }
    log::info!("public network: launches blocked{}", if lock { ", vault locked" } else { "" });
}

#[cfg(windows)]
const VPN_WORDS: [&str; 6] = ["vpn", "tap-", "wintun", "wireguard", "nordlynx", "tunnel"];

// PPPoE broadband dials as PPP too, so PPP is left out.
#[cfg(windows)]
fn vpn_like(if_type: u32, description: &str) -> bool {
    let description = description.to_lowercase();
    matches!(if_type, IF_TYPE_PROP_VIRTUAL | IF_TYPE_TUNNEL) || VPN_WORDS.iter().any(|w| description.contains(w))
}

#[cfg(windows)]
pub fn vpn_on() -> bool {
    let on = internet_adapter().is_some_and(|(if_type, description)| vpn_like(if_type, &description));
    if on {
        log::info!("network: a VPN seems to carry internet traffic");
    }
    on
}

#[cfg(unix)]
pub fn vpn_on() -> bool {
    let on = unix_vpn_interface();
    if on {
        log::info!("network: a VPN tunnel interface seems active");
    }
    on
}

#[cfg(not(any(windows, unix)))]
pub fn vpn_on() -> bool {
    false
}

#[cfg(unix)]
fn unix_vpn_interface() -> bool {
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: allocates linked list of network interfaces; freed with `freeifaddrs` below.
    if unsafe { libc::getifaddrs(&raw mut head) } != 0 || head.is_null() {
        return false;
    }
    let mut found = false;
    let mut cur = head;
    while !cur.is_null() {
        // SAFETY: `cur` walks a valid `getifaddrs` list until null.
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;
        let up = (ifa.ifa_flags as libc::c_int & (libc::IFF_UP | libc::IFF_RUNNING)) == (libc::IFF_UP | libc::IFF_RUNNING);
        if !up || ifa.ifa_name.is_null() || ifa.ifa_addr.is_null() {
            continue;
        }
        // SAFETY: `ifa_name` is a NUL-terminated C string while `head` is live.
        let name = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) }.to_string_lossy();
        let is_tunnel = name.starts_with("utun")
            || name.starts_with("ipsec")
            || name.starts_with("ppp")
            || name.starts_with("tun")
            || name.starts_with("tap")
            || name.starts_with("wg")
            || name.starts_with("tailscale")
            || name.starts_with("mullvad")
            || name.starts_with("nordlynx")
            || name.starts_with("proton");
        if !is_tunnel {
            continue;
        }
        // SAFETY: `ifa_addr` is non-null; check `sa_family` before casting.
        let family = unsafe { (*ifa.ifa_addr).sa_family as libc::c_int };
        if family == libc::AF_INET {
            let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
            let ip = u32::from_be(sin.sin_addr.s_addr);
            let octets = ip.to_be_bytes();
            // Skip loopback (127/8) and link-local (169.254/16).
            if octets[0] != 127 && !(octets[0] == 169 && octets[1] == 254) && ip != 0 {
                found = true;
                break;
            }
        } else if family == libc::AF_INET6 {
            let sin6 = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in6) };
            let b = sin6.sin6_addr.s6_addr;
            // Skip link-local (fe80::/10) and loopback (::1); macOS always creates system utuns with fe80:: only.
            let is_link_local = b[0] == 0xfe && (b[1] & 0xc0) == 0x80;
            let is_loopback = b[..15].iter().all(|&x| x == 0) && b[15] == 1;
            let is_unspec = b.iter().all(|&x| x == 0);
            if !is_link_local && !is_loopback && !is_unspec {
                found = true;
                break;
            }
        }
    }
    // SAFETY: frees the list allocated by `getifaddrs`.
    unsafe { libc::freeifaddrs(head) };
    found
}

pub fn vpn_hint() -> String {
    tr!("A VPN seems to be on, and Roblox refuses VPN addresses more often. Try without it, or leave Roblox and RoALT out of it (split tunneling).")
}

pub fn with_vpn_hint(why: String) -> String {
    if vpn_on() { format!("{why} {}", vpn_hint()) } else { why }
}

#[cfg(windows)]
fn internet_adapter() -> Option<(u32, String)> {
    let mut index = 0;
    // SAFETY: a route lookup into a local u32.
    if unsafe { GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut index) } != 0 {
        return None;
    }
    let flags = GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024;
    for _ in 0..3 {
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let first = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `buf` is `size` bytes, 8-aligned; Windows fills it with a list pointing inside it, read only while `buf` lives.
        unsafe {
            match GetAdaptersAddresses(AF_INET.0.into(), flags, None, Some(first), &mut size) {
                0 => {}
                e if e == ERROR_BUFFER_OVERFLOW.0 => continue,
                e => {
                    log::debug!("network: GetAdaptersAddresses failed ({e})");
                    return None;
                }
            }
            let mut next = first.cast_const();
            while let Some(a) = next.as_ref() {
                if a.Anonymous1.Anonymous.IfIndex == index {
                    return Some((a.IfType, a.Description.to_string().unwrap_or_default()));
                }
                next = a.Next;
            }
        }
        return None;
    }
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::Win32::Networking::NetworkListManager::{
        NLM_CONNECTIVITY_DISCONNECTED, NLM_CONNECTIVITY_IPV4_LOCALNETWORK, NLM_NETWORK_CATEGORY_PRIVATE,
    };

    fn net(category: NLM_NETWORK_CATEGORY, connectivity: NLM_CONNECTIVITY) -> Seen {
        Seen { category, connectivity }
    }

    #[test]
    fn only_public_networks_with_internet_count() {
        let home = || net(NLM_NETWORK_CATEGORY_PRIVATE, NLM_CONNECTIVITY_IPV4_INTERNET);
        let hyperv = net(NLM_NETWORK_CATEGORY_PUBLIC, NLM_CONNECTIVITY_IPV4_LOCALNETWORK);
        let cafe = net(NLM_NETWORK_CATEGORY_PUBLIC, NLM_CONNECTIVITY_IPV6_INTERNET);
        let gone = net(NLM_NETWORK_CATEGORY_PUBLIC, NLM_CONNECTIVITY_DISCONNECTED);
        assert!(!public_of(&[]));
        assert!(!public_of(&[home(), hyperv, gone]));
        assert!(public_of(&[home(), cafe]));
        let both = net(NLM_NETWORK_CATEGORY_PUBLIC, NLM_CONNECTIVITY(NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0));
        assert!(public_of(&[both]));
    }

    #[test]
    fn vpn_adapters_by_type_or_name() {
        const ETHERNET: u32 = 6;
        const PPP: u32 = 23;
        assert!(vpn_like(IF_TYPE_PROP_VIRTUAL, "WireGuard Tunnel"));
        assert!(vpn_like(IF_TYPE_TUNNEL, ""));
        assert!(vpn_like(ETHERNET, "TAP-Windows Adapter V9"));
        assert!(vpn_like(ETHERNET, "TAP-NordVPN Windows Adapter V9"));
        assert!(vpn_like(PPP, "Work VPN"));
        assert!(!vpn_like(ETHERNET, "Realtek PCIe GbE Family Controller"));
        assert!(!vpn_like(ETHERNET, "Hyper-V Virtual Ethernet Adapter"));
        assert!(!vpn_like(PPP, "Broadband Connection"));
    }
}
