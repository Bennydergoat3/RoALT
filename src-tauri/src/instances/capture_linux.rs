//! Linux live window preview capture.
//!
//! Capture priority:
//! 1. Cordial `devctl.sock` (`screenshot <tmp.png>` — works on both X11 and Wayland!)
//! 2. X11 `x11rb` `GetImage` (works for Sober and X11 windows)

use std::collections::HashMap;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};
use x11rb::rust_connection::RustConnection;

use super::super::window::{self, Shot, Thumb};

const MAX_CACHE: usize = 32;
const FRESH: Duration = Duration::from_millis(350);

struct CacheEntry {
    shot: Shot,
    max_w: u32,
}

#[derive(Default)]
struct State {
    cache: HashMap<u32, CacheEntry>,
    pending: HashMap<u32, u32>,
    unsupported: HashMap<u32, Instant>,
}

static SEQ: AtomicU32 = AtomicU32::new(1);
static WORKER: OnceLock<Arc<(Mutex<State>, Condvar)>> = OnceLock::new();

fn worker() -> &'static Arc<(Mutex<State>, Condvar)> {
    WORKER.get_or_init(|| {
        let shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let bg = shared.clone();
        let _ = std::thread::Builder::new().name("linux-capture".into()).spawn(move || {
            let (lock, cv) = &*bg;
            loop {
                let next = {
                    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                    while st.pending.is_empty() {
                        st = cv.wait(st).unwrap_or_else(|e| e.into_inner());
                    }
                    let (&wid, &max_w) = st.pending.iter().next().unwrap();
                    st.pending.remove(&wid);
                    (wid, max_w)
                };
                let (wid, max_w) = next;
                let captured = capture_one(wid, max_w);
                let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                match captured {
                    Some(thumb) => {
                        st.unsupported.remove(&wid);
                        if st.cache.len() >= MAX_CACHE
                            && let Some(&oldest) = st.cache.iter().min_by_key(|(_, v)| v.shot.at).map(|(k, _)| k)
                        {
                            st.cache.remove(&oldest);
                        }
                        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
                        st.cache.insert(
                            wid,
                            CacheEntry {
                                shot: Shot { thumb: Arc::new(thumb), seq, at: Instant::now() },
                                max_w,
                            },
                        );
                    }
                    None => {
                        st.unsupported.insert(wid, Instant::now());
                    }
                }
            }
        });
        shared
    })
}

pub fn request(wid: u32, max_w: u32, _remote: bool) {
    let (lock, cv) = &**worker();
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = st.cache.get(&wid)
        && entry.shot.at.elapsed() < FRESH
        && entry.max_w >= max_w
    {
        return;
    }
    let prev = st.pending.get(&wid).copied().unwrap_or(0);
    if max_w > prev {
        st.pending.insert(wid, max_w);
        cv.notify_one();
    }
}

pub fn last(wid: u32, max_w: Option<u32>, remote: bool) -> Option<Shot> {
    if let Some(w) = max_w {
        request(wid, w, remote);
    }
    let (lock, _) = &**worker();
    lock.lock().unwrap_or_else(|e| e.into_inner()).cache.get(&wid).map(|e| e.shot.clone())
}

pub fn unsupported(wid: u32, _remote: bool) -> bool {
    let (lock, _) = &**worker();
    let st = lock.lock().unwrap_or_else(|e| e.into_inner());
    !st.cache.contains_key(&wid) && st.unsupported.get(&wid).is_some_and(|t| t.elapsed() < Duration::from_secs(10))
}

fn capture_one(wid: u32, max_w: u32) -> Option<Thumb> {
    if let Some(pid) = window::pid_for_wid(wid)
        && let Some(thumb) = capture_cordial_devctl(pid, max_w)
    {
        return Some(thumb);
    }
    capture_x11(wid, max_w)
}

fn capture_cordial_devctl(pid: u32, max_w: u32) -> Option<Thumb> {
    let sock = crate::launcher::client::devctl_socket_for_pid(pid)?;
    let tmp = std::env::temp_dir().join(format!("roalt-shot-{}.png", uuid::Uuid::new_v4()));
    let mut stream = UnixStream::connect(&sock).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    writeln!(stream, "screenshot {}", tmp.display()).ok()?;
    drop(stream);

    let deadline = Instant::now() + Duration::from_millis(1500);
    let bytes = loop {
        if let Ok(meta) = std::fs::metadata(&tmp)
            && meta.len() > 64
            && let Ok(data) = std::fs::read(&tmp)
        {
            break Some(data);
        }
        if Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let _ = std::fs::remove_file(&tmp);
    let data = bytes?;
    let img = image::load_from_memory_with_format(&data, image::ImageFormat::Png).ok()?;
    let target_w = max_w.clamp(64, 1920);
    let scaled = if img.width() > target_w {
        let target_h = ((u64::from(img.height()) * u64::from(target_w)) / u64::from(img.width().max(1))).max(1) as u32;
        img.resize_exact(target_w, target_h, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = scaled.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(Thumb { width, height, rgba: rgba.into_raw() })
}

fn capture_x11(wid: u32, max_w: u32) -> Option<Thumb> {
    let (conn, _) = RustConnection::connect(None).ok()?;
    let geom = conn.get_geometry(wid).ok()?.reply().ok()?;
    let (src_w, src_h) = (u32::from(geom.width), u32::from(geom.height));
    if src_w == 0 || src_h == 0 || src_w > 8192 || src_h > 8192 {
        return None;
    }
    let reply = conn
        .get_image(ImageFormat::Z_PIXMAP, wid, 0, 0, geom.width, geom.height, u32::MAX)
        .ok()?
        .reply()
        .ok()?;
    if reply.depth != 24 && reply.depth != 32 {
        return None;
    }
    let mut rgba = reply.data;
    if rgba.len() < (src_w as usize) * (src_h as usize) * 4 {
        return None;
    }
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        px[3] = 255;
    }
    let target_w = max_w.clamp(64, 1920);
    if src_w <= target_w {
        return Some(Thumb { width: src_w, height: src_h, rgba });
    }
    let target_h = ((u64::from(src_h) * u64::from(target_w)) / u64::from(src_w)).max(1) as u32;
    let mut out = vec![0u8; (target_w as usize) * (target_h as usize) * 4];
    for y in 0..target_h {
        let sy = ((u64::from(y) * u64::from(src_h)) / u64::from(target_h)).min(u64::from(src_h - 1)) as usize;
        for x in 0..target_w {
            let sx = ((u64::from(x) * u64::from(src_w)) / u64::from(target_w)).min(u64::from(src_w - 1)) as usize;
            let src_off = (sy * (src_w as usize) + sx) * 4;
            let dst_off = ((y as usize) * (target_w as usize) + (x as usize)) * 4;
            out[dst_off..dst_off + 4].copy_from_slice(&rgba[src_off..src_off + 4]);
        }
    }
    Some(Thumb { width: target_w, height: target_h, rgba: out })
}
