#[cfg(windows)]
use windows::Win32::Foundation::{HLOCAL, LocalFree};
#[cfg(windows)]
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use zeroize::Zeroize;
use zeroize::Zeroizing;

#[cfg(any(windows, test))]
use crate::error::AppError;
use crate::error::Result;

pub const ENTROPY: &[u8] = b"RoALT/vault/v1";

pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
    protect_with(data, ENTROPY)
}

pub fn protect_sealed(sealed: &[u8]) -> Result<Vec<u8>> {
    #[cfg(target_os = "linux")]
    if !os_keyring_available() {
        return Ok(linux::local_envelope(sealed));
    }
    protect(sealed)
}

pub fn unprotect(blob_in: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    unprotect_with(blob_in, ENTROPY)
}

static KEY_REFUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn take_key_refused() -> bool {
    KEY_REFUSED.swap(false, std::sync::atomic::Ordering::SeqCst)
}

#[cfg(not(any(windows, test)))]
fn note_key_refused() {
    KEY_REFUSED.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn os_keyring_available() -> bool {
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
    #[cfg(target_os = "linux")]
    {
        linux::keyring_available()
    }
}

#[cfg(windows)]
pub fn protect_with(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    let (input, entropy) = (blob(data)?, blob(entropy)?);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input blobs point at live slices DPAPI only reads; DPAPI fills `out`.
    unsafe {
        CryptProtectData(&input, PCWSTR::null(), Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    }
    .map_err(|e| {
        log::error!("DPAPI protect failed: {e}");
        AppError::Crypto
    })?;
    Ok(take(out).to_vec())
}

#[cfg(windows)]
pub fn unprotect_with(blob_in: &[u8], entropy: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let (input, entropy) = (blob(blob_in)?, blob(entropy)?);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `protect`.
    unsafe { CryptUnprotectData(&input, None, Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }
        .map_err(|e| {
            log::error!("DPAPI unprotect failed: {e}");
            AppError::Crypto
        })?;
    Ok(take(out))
}

#[cfg(windows)]
fn blob(data: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
    let len = u32::try_from(data.len()).map_err(|_| AppError::Crypto)?;
    Ok(CRYPT_INTEGER_BLOB { cbData: len, pbData: data.as_ptr().cast_mut() })
}

#[cfg(windows)]
fn take(out: CRYPT_INTEGER_BLOB) -> Zeroizing<Vec<u8>> {
    if out.pbData.is_null() {
        return Zeroizing::new(Vec::new());
    }
    // SAFETY: on success DPAPI returns `cbData` bytes at `pbData`, allocated with LocalAlloc.
    unsafe {
        let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let copy = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        copy
    }
}

/// macOS unsigned-safe Login Keychain KEK + HKDF-SHA256 + AES-256-GCM wrapping.
/// Uses the standard Login Keychain (no `kSecUseDataProtectionKeychain`, which fails with
/// `errSecMissingEntitlement` on unsigned/ad-hoc builds) and stores a single 32-byte KEK.
#[cfg(target_os = "macos")]
mod mac {
    use std::sync::Mutex;

    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::{Aes256Gcm, Nonce};
    use hkdf::Hkdf;
    use sha2::Sha256;
    use zeroize::Zeroizing;

    use crate::error::{AppError, Result};

    const MAGIC: &[u8; 4] = b"ROK1";
    #[cfg(not(test))]
    const SERVICE: &str = "com.inspectsoftware.roalt.vault";
    #[cfg(not(test))]
    const ACCOUNT: &str = "os-wrap-v1";
    #[cfg(not(test))]
    const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

    static CACHED_KEK: Mutex<Option<Zeroizing<[u8; 32]>>> = Mutex::new(None);

    fn load_or_create_kek() -> Result<Zeroizing<[u8; 32]>> {
        if let Some(k) = CACHED_KEK.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return Ok(k.clone());
        }
        #[cfg(test)]
        {
            let k = Zeroizing::new([0x5Au8; 32]);
            *CACHED_KEK.lock().unwrap_or_else(|e| e.into_inner()) = Some(k.clone());
            Ok(k)
        }
        #[cfg(not(test))]
        {
            let mut guard = CACHED_KEK.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(k) = guard.as_ref() {
                return Ok(k.clone());
            }
            if let Ok(hex_key) = std::env::var("ROALT_TEST_OS_KEY")
                && let Ok(bytes) = hex::decode(hex_key.trim())
                && bytes.len() == 32
            {
                let mut arr = Zeroizing::new([0u8; 32]);
                arr.copy_from_slice(&bytes);
                *guard = Some(arr.clone());
                return Ok(arr);
            }
            match security_framework::passwords::get_generic_password(SERVICE, ACCOUNT) {
                Ok(raw) => {
                    if raw.len() != 32 {
                        log::error!("macOS Keychain wrapping key has unexpected length {}", raw.len());
                        return Err(AppError::Crypto);
                    }
                    let mut arr = Zeroizing::new([0u8; 32]);
                    arr.copy_from_slice(&raw);
                    *guard = Some(arr.clone());
                    Ok(arr)
                }
                Err(e) if e.code() == ERR_SEC_ITEM_NOT_FOUND => {
                    let mut arr = Zeroizing::new([0u8; 32]);
                    getrandom::fill(arr.as_mut_slice()).map_err(|_| AppError::Crypto)?;
                    security_framework::passwords::set_generic_password(SERVICE, ACCOUNT, arr.as_slice()).map_err(|err| {
                        log::error!("macOS Keychain store failed: {err}");
                        AppError::Crypto
                    })?;
                    *guard = Some(arr.clone());
                    Ok(arr)
                }
                Err(e) => {
                    // Never overwrite an existing Keychain key on access-denied or locked-keychain errors.
                    log::error!("macOS Keychain read failed (code {}): {e}", e.code());
                    super::note_key_refused();
                    Err(AppError::Crypto)
                }
            }
        }
    }

    fn subkey(kek: &[u8; 32], entropy: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
        let hk = Hkdf::<Sha256>::new(Some(entropy), kek);
        let mut okm = Zeroizing::new([0u8; 32]);
        hk.expand(b"roalt-os-wrap-v1", okm.as_mut_slice()).map_err(|_| AppError::Crypto)?;
        Ok(okm)
    }

    pub fn protect_with(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
        let kek = load_or_create_kek()?;
        let key = subkey(&kek, entropy)?;
        let cipher = Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| AppError::Crypto)?;
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).map_err(|_| AppError::Crypto)?;
        let ct = cipher
            .encrypt(&Nonce::from(nonce), Payload { msg: data, aad: entropy })
            .map_err(|_| AppError::Crypto)?;
        let mut out = Vec::with_capacity(MAGIC.len() + nonce.len() + ct.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    pub fn unprotect_with(blob_in: &[u8], entropy: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        if blob_in.len() < MAGIC.len() + 12 + 16 || &blob_in[..MAGIC.len()] != MAGIC {
            return Err(AppError::Crypto);
        }
        let kek = load_or_create_kek()?;
        let key = subkey(&kek, entropy)?;
        let cipher = Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| AppError::Crypto)?;
        let nonce: [u8; 12] = blob_in[MAGIC.len()..MAGIC.len() + 12].try_into().map_err(|_| AppError::Crypto)?;
        let ct = &blob_in[MAGIC.len() + 12..];
        let pt = cipher
            .decrypt(&Nonce::from(nonce), Payload { msg: ct, aad: entropy })
            .map_err(|_| AppError::Crypto)?;
        Ok(Zeroizing::new(pt))
    }
}

#[cfg(target_os = "macos")]
pub use mac::{protect_with, unprotect_with};

/// Linux Freedesktop Secret Service (`oo7`) KEK + HKDF-SHA256 + AES-256-GCM wrapping.
///
/// Uses the same `ROK1` cryptographic envelope as macOS Keychain.
/// - For vault secrets (`RoALT/vault/v1`), Secret Service is strictly required: if no keyring
///   daemon (GNOME Keyring, KWallet, KeePassXC, oo7-daemon) is available, wrapping is refused so
///   the user is directed to set a Master Password rather than falling back to weak `/etc/machine-id`.
/// - When no keyring daemon is available, a `ROL1` local-only envelope (`0600`) holds the outer
///   SQLCipher DB metadata key (`RoALT/db/v1`), so RoALT can present the Master Password screen, and
///   vault keys already sealed with the master password or its recovery code.
#[cfg(target_os = "linux")]
mod linux {
    use std::sync::{Mutex, OnceLock};

    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::{Aes256Gcm, Nonce};
    use hkdf::Hkdf;
    use sha2::Sha256;
    use zeroize::Zeroizing;

    use crate::error::{AppError, Result};

    const MAGIC_KEYRING: &[u8; 4] = b"ROK1";
    const MAGIC_LOCAL: &[u8; 4] = b"ROL1";
    const DB_ENTROPY: &[u8] = b"RoALT/db/v1";
    #[cfg_attr(test, allow(dead_code))]
    const SERVICE: &str = "com.inspectsoftware.roalt.vault";
    #[cfg_attr(test, allow(dead_code))]
    const ACCOUNT: &str = "os-wrap-v1";

    static CACHED_KEK: Mutex<Option<Zeroizing<[u8; 32]>>> = Mutex::new(None);
    static KEYRING_OK: OnceLock<bool> = OnceLock::new();

    #[cfg_attr(test, allow(dead_code))]
    fn run_oo7<T: Send + 'static>(f: impl FnOnce() -> std::result::Result<T, String> + Send + 'static) -> std::result::Result<T, String> {
        // Dedicated worker thread avoids panicking when called from inside a Tokio runtime.
        std::thread::Builder::new()
            .name("roalt-keyring".into())
            .spawn(f)
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|_| "keyring thread panicked".to_owned())?
    }

    #[cfg_attr(test, allow(dead_code))]
    fn probe_or_load_kek(create: bool) -> std::result::Result<Option<Zeroizing<[u8; 32]>>, String> {
        run_oo7(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            rt.block_on(async move {
                let keyring = oo7::Keyring::new().await.map_err(|e| e.to_string())?;
                keyring.unlock().await.map_err(|e| e.to_string())?;
                let attrs = [("application", SERVICE), ("account", ACCOUNT)];
                let items = keyring.search_items(&attrs).await.map_err(|e| e.to_string())?;
                if let Some(item) = items.first() {
                    if item.is_locked().await.unwrap_or(false) {
                        let _ = item.unlock().await;
                    }
                    let secret = item.secret().await.map_err(|e| e.to_string())?;
                    let raw: &[u8] = secret.as_ref();
                    if raw.len() != 32 {
                        return Err(format!("unexpected keyring key length {}", raw.len()));
                    }
                    let mut arr = Zeroizing::new([0u8; 32]);
                    arr.copy_from_slice(raw);
                    return Ok(Some(arr));
                }
                if !create {
                    return Ok(None);
                }
                let mut arr = Zeroizing::new([0u8; 32]);
                getrandom::fill(arr.as_mut_slice()).map_err(|e| e.to_string())?;
                keyring
                    .create_item("RoALT Vault Key", &attrs, arr.as_slice(), true)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(Some(arr))
            })
        })
    }

    pub fn keyring_available() -> bool {
        *KEYRING_OK.get_or_init(|| {
            #[cfg(test)]
            {
                true
            }
            #[cfg(not(test))]
            {
                if std::env::var("ROALT_TEST_OS_KEY").is_ok_and(|k| hex::decode(k.trim()).is_ok_and(|b| b.len() == 32)) {
                    return true;
                }
                match probe_or_load_kek(false) {
                    Ok(Some(k)) => {
                        *CACHED_KEK.lock().unwrap_or_else(|e| e.into_inner()) = Some(k);
                        true
                    }
                    Ok(None) => true,
                    Err(e) => {
                        log::info!("Linux Secret Service unavailable ({e}); master password required");
                        false
                    }
                }
            }
        })
    }

    fn load_or_create_kek(create: bool) -> Result<Zeroizing<[u8; 32]>> {
        if let Some(k) = CACHED_KEK.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return Ok(k.clone());
        }
        #[cfg(test)]
        {
            let _ = create;
            let k = Zeroizing::new([0x5Au8; 32]);
            *CACHED_KEK.lock().unwrap_or_else(|e| e.into_inner()) = Some(k.clone());
            Ok(k)
        }
        #[cfg(not(test))]
        {
            let mut guard = CACHED_KEK.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(k) = guard.as_ref() {
                return Ok(k.clone());
            }
            if let Ok(hex_key) = std::env::var("ROALT_TEST_OS_KEY")
                && let Ok(bytes) = hex::decode(hex_key.trim())
                && bytes.len() == 32
            {
                let mut arr = Zeroizing::new([0u8; 32]);
                arr.copy_from_slice(&bytes);
                let _ = KEYRING_OK.set(true);
                *guard = Some(arr.clone());
                return Ok(arr);
            }
            match probe_or_load_kek(create) {
                Ok(Some(arr)) => {
                    let _ = KEYRING_OK.set(true);
                    *guard = Some(arr.clone());
                    Ok(arr)
                }
                Ok(None) => Err(AppError::Crypto),
                Err(e) => {
                    log::error!("Linux Secret Service failed: {e}");
                    super::note_key_refused();
                    let _ = KEYRING_OK.set(false);
                    Err(AppError::Invalid(
                        "No Linux Secret Service keyring is available. Start GNOME Keyring or KWallet, or use a master password.".into(),
                    ))
                }
            }
        }
    }

    fn subkey(kek: &[u8; 32], entropy: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
        let hk = Hkdf::<Sha256>::new(Some(entropy), kek);
        let mut okm = Zeroizing::new([0u8; 32]);
        hk.expand(b"roalt-os-wrap-v1", okm.as_mut_slice()).map_err(|_| AppError::Crypto)?;
        Ok(okm)
    }

    pub fn local_envelope(data: &[u8]) -> Vec<u8> {
        [MAGIC_LOCAL, data].concat()
    }

    pub fn protect_with(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
        if !keyring_available() {
            if entropy == DB_ENTROPY {
                return Ok(local_envelope(data));
            }
            return Err(AppError::Invalid(
                "No Linux Secret Service keyring is available. Start GNOME Keyring or KWallet, or use a master password.".into(),
            ));
        }
        let kek = load_or_create_kek(true)?;
        let key = subkey(&kek, entropy)?;
        let cipher = Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| AppError::Crypto)?;
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).map_err(|_| AppError::Crypto)?;
        let ct = cipher
            .encrypt(&Nonce::from(nonce), Payload { msg: data, aad: entropy })
            .map_err(|_| AppError::Crypto)?;
        let mut out = Vec::with_capacity(MAGIC_KEYRING.len() + nonce.len() + ct.len());
        out.extend_from_slice(MAGIC_KEYRING);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    pub fn unprotect_with(blob_in: &[u8], entropy: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        if let Some(data) = blob_in.strip_prefix(MAGIC_LOCAL) {
            return Ok(Zeroizing::new(data.to_vec()));
        }
        if blob_in.len() < MAGIC_KEYRING.len() + 12 + 16 || &blob_in[..MAGIC_KEYRING.len()] != MAGIC_KEYRING {
            return Err(AppError::Crypto);
        }
        let kek = load_or_create_kek(false)?;
        let key = subkey(&kek, entropy)?;
        let cipher = Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| AppError::Crypto)?;
        let nonce: [u8; 12] = blob_in[MAGIC_KEYRING.len()..MAGIC_KEYRING.len() + 12]
            .try_into()
            .map_err(|_| AppError::Crypto)?;
        let ct = &blob_in[MAGIC_KEYRING.len() + 12..];
        let pt = cipher
            .decrypt(&Nonce::from(nonce), Payload { msg: ct, aad: entropy })
            .map_err(|_| AppError::Crypto)?;
        Ok(Zeroizing::new(pt))
    }
}

#[cfg(target_os = "linux")]
pub use linux::{protect_with, unprotect_with};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip() {
        let wrapped = protect(b"data key").unwrap();
        assert_ne!(wrapped.as_slice(), b"data key");
        assert_eq!(unprotect(&wrapped).unwrap().as_slice(), b"data key");
        assert!(matches!(unprotect(b"not a dpapi blob"), Err(AppError::Crypto)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sealed_keys_open_without_a_keyring() {
        assert_eq!(unprotect(&linux::local_envelope(b"sealed")).unwrap().as_slice(), b"sealed");
    }
}
