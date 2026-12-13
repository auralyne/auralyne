// Secure token storage, one implementation per OS:
// - Windows: Credential Manager (CredReadW/CredWriteW/CredDeleteW)
// - macOS:   Keychain via the `keyring` crate
// - Linux:   Secret Service (GNOME Keyring / KWallet) via `keyring`
// Errors are propagated to the caller; nothing is silently swallowed.

#[cfg(windows)]
mod imp {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::*;
    use windows::Win32::Security::Credentials::*;

    pub const CREDENTIAL_TARGET: &str = "Auralyne_Runner_Token";

    pub fn store(token: &str) -> Result<bool, String> {
        unsafe {
            let mut target: Vec<u16> = OsString::from(CREDENTIAL_TARGET).encode_wide().collect();
            let mut username: Vec<u16> = OsString::from("Auralyne").encode_wide().collect();
            let credential_blob: Vec<u8> = token.as_bytes().to_vec();

            let cred = CREDENTIALW {
                Flags: CRED_FLAGS(0),
                Type: CRED_TYPE_GENERIC,
                TargetName: PWSTR(target.as_mut_ptr()),
                Comment: PWSTR(std::ptr::null_mut()),
                LastWritten: FILETIME::default(),
                CredentialBlobSize: credential_blob.len() as u32,
                CredentialBlob: credential_blob.as_ptr() as *mut u8,
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                AttributeCount: 0,
                Attributes: std::ptr::null_mut(),
                TargetAlias: PWSTR(std::ptr::null_mut()),
                UserName: PWSTR(username.as_mut_ptr()),
            };

            match CredWriteW(&cred, 0) {
                Ok(()) => Ok(true),
                Err(e) => Err(format!("Failed to store credential: {:?}", e)),
            }
        }
    }

    pub fn retrieve() -> Result<String, String> {
        unsafe {
            let target: Vec<u16> = OsString::from(CREDENTIAL_TARGET).encode_wide().collect();
            let mut p_credential: *mut CREDENTIALW = std::ptr::null_mut();

            match CredReadW(
                PCWSTR(target.as_ptr()),
                CRED_TYPE_GENERIC,
                0,
                &mut p_credential,
            ) {
                Ok(()) => {
                    let credential = &*p_credential;
                    let blob = std::slice::from_raw_parts(
                        credential.CredentialBlob,
                        credential.CredentialBlobSize as usize,
                    );
                    let token = String::from_utf8_lossy(blob).to_string();
                    CredFree(p_credential as *mut _);
                    Ok(token)
                }
                Err(_) => Err("Token not found in credential manager".to_string()),
            }
        }
    }

    pub fn delete() -> Result<bool, String> {
        unsafe {
            let target: Vec<u16> = OsString::from(CREDENTIAL_TARGET).encode_wide().collect();
            match CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, 0) {
                Ok(()) => Ok(true),
                Err(_) => Err("Failed to delete credential".to_string()),
            }
        }
    }
}

#[cfg(unix)]
mod imp {
    use keyring::Entry;

    const SERVICE: &str = "auralyne";
    const ACCOUNT: &str = "Auralyne_Runner_Token";

    fn entry() -> Result<Entry, String> {
        Entry::new(SERVICE, ACCOUNT)
            .map_err(|e| format!("Failed to access OS credential store: {}", e))
    }

    pub fn store(token: &str) -> Result<bool, String> {
        entry()?
            .set_password(token)
            .map(|_| true)
            .map_err(|e| format!("Failed to store credential: {}", e))
    }

    pub fn retrieve() -> Result<String, String> {
        entry()?
            .get_password()
            .map_err(|e| format!("Token not found in OS credential store: {}", e))
    }

    pub fn delete() -> Result<bool, String> {
        match entry()?.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(true),
            Err(e) => Err(format!("Failed to delete credential: {}", e)),
        }
    }
}

pub fn store_token(token: &str) -> Result<bool, String> {
    imp::store(token)
}

pub fn retrieve_token() -> Result<String, String> {
    imp::retrieve()
}

pub fn delete_token() -> Result<bool, String> {
    imp::delete()
}
