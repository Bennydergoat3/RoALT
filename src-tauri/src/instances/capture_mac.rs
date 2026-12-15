//! macOS live window capture for previews & Remote Dashboard.
//!
//! Uses `CGWindowListCreateImage` dynamically (avoids SDK deprecation warnings under `-D warnings`)
//! gated on `CGPreflightScreenCaptureAccess()` so background ticks never trigger surprise prompts.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use objc2_core_foundation::{CGPoint, CGRect, CFRetained, CGSize};
use objc2_core_graphics::{
    CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGWindowImageOption, CGWindowListOption, CGRectNull,
};

use super::{Pictures, level_for};
use crate::instances::window::{Shot, Thumb};

const IDLE: Duration = Duration::from_secs(5);
const MIN_STEP: Duration = Duration::from_millis(60);

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: Option<&CGColorSpace>,
        bitmap_info: u32,
    ) -> Option<NonNull<CGContext>>;
}

type CreateWindowImageFn = unsafe extern "C" fn(CGRect, u32, u32, u32) -> *mut CGImage;

fn create_window_image_fn() -> Option<CreateWindowImageFn> {
    static FN: OnceLock<Option<CreateWindowImageFn>> = OnceLock::new();
    *FN.get_or_init(|| {
        // SAFETY: resolves CoreGraphics symbol at runtime without triggering compile-time deprecation.
        let sym = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"CGWindowListCreateImage".as_ptr()) };
        if sym.is_null() {
            None
        } else {
            // SAFETY: symbol matches Apple's CGWindowListCreateImage C ABI.
            Some(unsafe { std::mem::transmute::<*mut c_void, CreateWindowImageFn>(sym) })
        }
    })
}

struct Request {
    wid: u32,
    max_w: u32,
}

static SHOTS: LazyLock<Mutex<HashMap<u32, Pictures>>> = LazyLock::new(Mutex::default);
static NEXT_SEQ: AtomicU32 = AtomicU32::new(1);
static UNAVAILABLE: AtomicBool = AtomicBool::new(false);

fn shots() -> MutexGuard<'static, HashMap<u32, Pictures>> {
    SHOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn barred() -> bool {
    UNAVAILABLE.load(Ordering::Relaxed)
        || create_window_image_fn().is_none()
        || !crate::platform::screen_recording_granted()
}

pub fn request(wid: u32, max_w: u32, _remote: bool) {
    if barred() {
        return;
    }
    static WORKER: OnceLock<Sender<Request>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        if let Err(e) = std::thread::Builder::new().name("capture".into()).spawn(move || run(&rx)) {
            log::warn!("live previews off: {e}");
        }
        tx
    });
    if worker.send(Request { wid, max_w }).is_err() {
        UNAVAILABLE.store(true, Ordering::Relaxed);
    }
}

pub fn last(wid: u32, max_w: Option<u32>, remote: bool) -> Option<Shot> {
    if barred() {
        return None;
    }
    shots().get(&wid).and_then(|p| p.pick(max_w, remote)).cloned()
}

pub fn unsupported(_wid: u32, _remote: bool) -> bool {
    barred()
}

fn run(requests: &Receiver<Request>) {
    let mut last_at: HashMap<u32, Instant> = HashMap::new();
    let mut swept = Instant::now();
    loop {
        let mut wanted: HashMap<u32, HashSet<u32>> = HashMap::new();
        match requests.recv_timeout(IDLE) {
            Ok(first) => {
                for r in std::iter::once(first).chain(requests.try_iter()) {
                    wanted.entry(r.wid).or_default().insert(r.max_w);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if crate::platform::screen_recording_granted() {
            for (wid, widths) in wanted {
                if last_at.get(&wid).is_some_and(|t| t.elapsed() < MIN_STEP) {
                    continue;
                }
                if let Some(img) = grab_window(wid) {
                    last_at.insert(wid, Instant::now());
                    let src_w = CGImage::width(Some(&img)) as u32;
                    let src_h = CGImage::height(Some(&img)) as u32;
                    if src_w == 0 || src_h == 0 {
                        continue;
                    }
                    let mut levels: HashSet<u32> = HashSet::new();
                    for max_w in widths {
                        levels.insert(level_for(src_w, max_w));
                    }
                    for level in levels {
                        let out_w = (src_w >> level).max(1);
                        let out_h = (src_h >> level).max(1);
                        if let Some(rgba) = render_rgba(&img, out_w, out_h) {
                            let shot = Shot {
                                thumb: Arc::new(Thumb { width: out_w, height: out_h, rgba }),
                                seq: NEXT_SEQ.fetch_add(1, Ordering::Relaxed),
                                at: Instant::now(),
                            };
                            shots().entry(wid).or_default().put(src_w, level, shot);
                        }
                    }
                }
            }
        }
        if swept.elapsed() >= IDLE {
            swept = Instant::now();
            last_at.retain(|_, t| t.elapsed() < IDLE * 3);
            shots().retain(|wid, _| last_at.contains_key(wid));
        }
    }
}

fn grab_window(wid: u32) -> Option<CFRetained<CGImage>> {
    let f = create_window_image_fn()?;
    let list_opt = CGWindowListOption::OptionIncludingWindow.0;
    let img_opt = (CGWindowImageOption::BoundsIgnoreFraming | CGWindowImageOption::NominalResolution).0;
    // SAFETY: valid CGRectNull + flags; returned CGImage follows CoreFoundation Create Rule.
    let raw = unsafe { f(CGRectNull, list_opt, wid, img_opt) };
    let ptr = NonNull::new(raw)?;
    // SAFETY: `ptr` is non-null and owned by us (Create Rule).
    Some(unsafe { CFRetained::from_raw(ptr) })
}

fn render_rgba(img: &CGImage, w: u32, h: u32) -> Option<Vec<u8>> {
    let (wu, hu) = (w as usize, h as usize);
    let mut buf = vec![0u8; wu.checked_mul(hu)?.checked_mul(4)?];
    let space = CGColorSpace::new_device_rgb()?;
    // 8 bpc, 32 bpp RGBA (kCGImageAlphaNoneSkipLast = 5, default byte order = R, G, B, X).
    let bitmap_info = CGImageAlphaInfo::NoneSkipLast.0;
    // SAFETY: `buf` is valid for `wu * hu * 4` bytes for the entire lifetime of `ctx`.
    let ctx_ptr = unsafe {
        CGBitmapContextCreate(
            buf.as_mut_ptr().cast(),
            wu,
            hu,
            8,
            wu * 4,
            Some(&space),
            bitmap_info,
        )
    }?;
    // SAFETY: `ctx_ptr` follows the CoreFoundation Create Rule.
    let ctx = unsafe { CFRetained::from_raw(ctx_ptr) };
    let rect = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize { width: f64::from(w), height: f64::from(h) },
    };
    CGContext::draw_image(Some(&ctx), rect, Some(img));
    drop(ctx);
    for px in buf.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    Some(buf)
}
