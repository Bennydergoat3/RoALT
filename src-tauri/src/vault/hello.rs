#[cfg(windows)]
use windows::Security::Credentials::UI::{
    UserConsentVerificationResult as Outcome, UserConsentVerifier, UserConsentVerifierAvailability,
};
#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
#[cfg(windows)]
use windows::core::{HSTRING, factory};
#[cfg(windows)]
use windows_future::IAsyncOperation;

#[cfg(windows)]
use crate::error::{AppError, Result};

#[cfg(windows)]
pub async fn windows_hello(window: &tauri::WebviewWindow, message: &str) -> Result<()> {
    // HWND is not Send; its address is.
    let hwnd = window.hwnd()?.0 as isize;
    let message = HSTRING::from(message);
    tauri::async_runtime::spawn_blocking(move || verify(HWND(hwnd as *mut _), &message))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
}

#[cfg(windows)]
pub async fn hello_available() -> bool {
    tauri::async_runtime::spawn_blocking(|| {
        UserConsentVerifier::CheckAvailabilityAsync()
            .and_then(|op| op.join())
            .inspect_err(|e| log::warn!("windows hello availability check failed: {e}"))
            .is_ok_and(|a| a == UserConsentVerifierAvailability::Available)
    })
    .await
    .unwrap_or_else(|e| {
        log::warn!("windows hello availability check failed: {e}");
        false
    })
}

#[cfg(windows)]
fn verify(hwnd: HWND, message: &HSTRING) -> Result<()> {
    let available = UserConsentVerifier::CheckAvailabilityAsync().and_then(|op| op.join()).map_err(failed)?;
    if available != UserConsentVerifierAvailability::Available {
        return Err(AppError::Invalid(tr!("Windows Hello isn't set up. Set a master password in Settings to reveal, copy, or export cookies.")));
    }
    let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>().map_err(failed)?;
    // SAFETY: `hwnd` is the live main window; the call only reads it to parent the prompt.
    let op: IAsyncOperation<Outcome> =
        unsafe { interop.RequestVerificationForWindowAsync(hwnd, message) }.map_err(failed)?;
    match op.join().map_err(failed)? {
        Outcome::Verified => Ok(()),
        Outcome::Canceled => Err(AppError::Cancelled),
        Outcome::DeviceBusy => Err(AppError::Invalid(tr!("Windows Hello is busy. Try again."))),
        Outcome::RetriesExhausted => Err(AppError::Invalid(tr!("Too many failed attempts. Try again later."))),
        other => {
            log::warn!("windows hello couldn't verify: {other:?}");
            Err(AppError::Invalid(tr!("Windows Hello couldn't verify you.")))
        }
    }
}

#[cfg(windows)]
fn failed(e: windows::core::Error) -> AppError {
    AppError::Invalid(tr!("Windows Hello failed: {why}", why = e.message()))
}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::mpsc;

    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSError, NSString};

    use crate::error::{AppError, Result};

    // LAPolicyDeviceOwnerAuthentication = 2 (Touch ID with automatic macOS account password fallback).
    const POLICY_DEVICE_OWNER: isize = 2;
    const LA_USER_CANCEL: isize = -2;
    const LA_SYSTEM_CANCEL: isize = -4;
    const LA_APP_CANCEL: isize = -9;

    #[link(name = "LocalAuthentication", kind = "framework")]
    unsafe extern "C" {}

    fn new_context() -> Option<Retained<AnyObject>> {
        let cls = AnyClass::get(c"LAContext")?;
        // SAFETY: allocates and initializes a standard LAContext object.
        unsafe { msg_send![cls, new] }
    }

    pub async fn hello_available() -> bool {
        tauri::async_runtime::spawn_blocking(|| {
            let Some(ctx) = new_context() else { return false };
            let mut err: *mut NSError = std::ptr::null_mut();
            // SAFETY: queries LocalAuthentication availability with an out-error pointer.
            let ok: Bool = unsafe { msg_send![&*ctx, canEvaluatePolicy: POLICY_DEVICE_OWNER, error: &mut err] };
            ok.as_bool()
        })
        .await
        .unwrap_or(false)
    }

    pub async fn windows_hello(_window: &tauri::WebviewWindow, message: &str) -> Result<()> {
        let reason = message.to_owned();
        tauri::async_runtime::spawn_blocking(move || verify_macos(&reason))
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    }

    fn verify_macos(reason: &str) -> Result<()> {
        let ctx = new_context().ok_or_else(|| {
            AppError::Invalid(tr!("Windows Hello isn't set up. Set a master password in Settings to reveal, copy, or export cookies."))
        })?;
        let mut err: *mut NSError = std::ptr::null_mut();
        // SAFETY: checks whether Touch ID or macOS password auth is available.
        let can: Bool = unsafe { msg_send![&*ctx, canEvaluatePolicy: POLICY_DEVICE_OWNER, error: &mut err] };
        if !can.as_bool() {
            return Err(AppError::Invalid(tr!("Windows Hello isn't set up. Set a master password in Settings to reveal, copy, or export cookies.")));
        }
        let (tx, rx) = mpsc::channel::<std::result::Result<(), (isize, String)>>();
        let reply = RcBlock::new(move |success: Bool, error: *mut NSError| {
            let res = if success.as_bool() {
                Ok(())
            } else if !error.is_null() {
                // SAFETY: `error` is a live NSError passed to the reply block.
                let (code, msg) = unsafe { ((*error).code(), (*error).localizedDescription().to_string()) };
                Err((code, msg))
            } else {
                Err((0, "authentication failed".into()))
            };
            let _ = tx.send(res);
        });
        let ns_reason = NSString::from_str(reason);
        // SAFETY: `ctx`, `ns_reason`, and `reply` are valid ObjC objects; `reply` is copied by LAContext.
        unsafe {
            let _: () = msg_send![&*ctx, evaluatePolicy: POLICY_DEVICE_OWNER, localizedReason: &*ns_reason, reply: &*reply];
        }
        match rx.recv() {
            Ok(Ok(())) => Ok(()),
            Ok(Err((LA_USER_CANCEL | LA_SYSTEM_CANCEL | LA_APP_CANCEL, _))) => Err(AppError::Cancelled),
            Ok(Err((_, msg))) => Err(AppError::Invalid(tr!("Windows Hello failed: {why}", why = msg))),
            Err(_) => Err(AppError::Cancelled),
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac::{hello_available, windows_hello};

#[cfg(target_os = "linux")]
pub async fn hello_available() -> bool {
    false
}

#[cfg(target_os = "linux")]
pub async fn windows_hello(_window: &tauri::WebviewWindow, _reason: &str) -> crate::error::Result<()> {
    Err(crate::error::AppError::Invalid("Set a master password to lock and reveal vault secrets on Linux.".into()))
}
