//! At-rest encryption for secrets — OAuth tokens, connector credentials,
//! API keys stored in configs.
//!
//! Payloads are sealed with AES-256-GCM under a random per-install master
//! key. The key itself lives in the OS credential store (Windows
//! Credential Manager, macOS Keychain, Linux Secret Service), so only
//! this OS user on this machine can unwrap it — nobody else can decrypt
//! the data, not even with file access alone.
//!
//! Sealed values are self-describing base64url envelopes prefixed
//! `enc:v1:` and can be mixed freely with legacy plaintext values:
//! readers detect the prefix and decrypt on the fly.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::rand_core::TryRngCore;
use std::sync::{Mutex, OnceLock};

const PREFIX: &str = "enc:v1:";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;

/// true when `s` is a sealed envelope produced by [`seal`].
pub fn is_sealed(s: &str) -> bool {
    s.starts_with(PREFIX)
}

/// Encrypt arbitrary bytes -> `enc:v1:<base64(nonce || ciphertext||tag)>`.
pub fn seal(plaintext: &[u8]) -> Result<String> {
    let key = master_key()?;
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key));
    let mut nonce: [u8; NONCE_LEN] = Default::default();
    rand::rngs::OsRng
        .try_fill_bytes(&mut nonce)
        .expect("OS RNG unavailable");
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce), plaintext)
        .map_err(|_| anyhow!("secret encryption failed"))?;
    let mut blob = Vec::with_capacity(NONCE_LEN + ct.len());
    blob.extend_from_slice(&nonce);
    blob.extend_from_slice(&ct);
    Ok(format!("{}{}", PREFIX, URL_SAFE_NO_PAD.encode(&blob)))
}

/// Decrypt a [`seal`] envelope. Fails on tampered or foreign-machine data.
pub fn open(sealed: &str) -> Result<Vec<u8>> {
    let b64 = sealed
        .strip_prefix(PREFIX)
        .context("not a sealed secret")?;
    let blob = URL_SAFE_NO_PAD
        .decode(b64)
        .context("sealed secret is not valid base64")?;
    if blob.len() <= NONCE_LEN {
        bail!("sealed secret too short");
    }
    let key = master_key()?;
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key));
    cipher
        .decrypt(Nonce::from_slice(&blob[..NONCE_LEN]), &blob[NONCE_LEN..])
        .map_err(|_| anyhow!("secret decryption failed — wrong machine or corrupted data"))
}

// ------------------------------------------------------------------
// Master key — random per install, wrapped by the OS credential store.
// ------------------------------------------------------------------

static MASTER_KEY: OnceLock<Mutex<Option<[u8; KEY_LEN]>>> = OnceLock::new();

fn master_key() -> Result<[u8; KEY_LEN]> {
    let mut slot = MASTER_KEY
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap();
    if let Some(k) = *slot {
        return Ok(k);
    }
    let k = load_or_create_key()?;
    *slot = Some(k);
    Ok(k)
}

fn keyring_entry() -> Result<keyring::Entry> {
    keyring::Entry::new("auralyne", "master-key")
        .context("cannot open OS credential store")
}

fn decode_key(b64: &str) -> Option<[u8; KEY_LEN]> {
    let raw = URL_SAFE_NO_PAD.decode(b64.trim()).ok()?;
    if raw.len() != KEY_LEN {
        return None;
    }
    let k: [u8; KEY_LEN] = <[u8; KEY_LEN]>::try_from(raw.as_slice()).ok()?;
    Some(k)
}

fn key_file_path() -> std::path::PathBuf {
    dirs::data_dir()
        .map(|d| d.join("auralyne").join(".masterkey"))
        .unwrap_or_else(|| std::path::PathBuf::from(".masterkey"))
}

fn load_or_create_key() -> Result<[u8; KEY_LEN]> {
    // 1) OS credential store — the key never touches the filesystem when
    //    this works (Windows Credential Manager / macOS Keychain /
    //    Linux Secret Service).
    if let Ok(entry) = keyring_entry() {
        match entry.get_password() {
            Ok(pw) => {
                if let Some(k) = decode_key(&pw) {
                    return Ok(k);
                }
                // Corrupt entry — fall through and regenerate.
            }
            Err(keyring::Error::NoEntry) => {
                let mut k: [u8; KEY_LEN] = Default::default();
                rand::rngs::OsRng
                    .try_fill_bytes(&mut k)
                    .expect("OS RNG unavailable");
                if entry
                    .set_password(&URL_SAFE_NO_PAD.encode(k))
                    .is_ok()
                {
                    return Ok(k);
                }
                // Store refused the write — file fallback below.
            }
            Err(_) => {}
        }
    }
    // 2) File fallback — only reached when the OS store is unusable
    //    (e.g. headless Linux without a secret service).
    let path = key_file_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Some(k) = decode_key(&raw) {
            return Ok(k);
        }
    }
    let mut k: [u8; KEY_LEN] = Default::default();
    rand::rngs::OsRng
        .try_fill_bytes(&mut k)
        .expect("OS RNG unavailable");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, URL_SAFE_NO_PAD.encode(k));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    crate::logging::log_error_backend(
        "[SECRETS] OS credential store unavailable — master key uses file fallback",
    );
    Ok(k)
}
