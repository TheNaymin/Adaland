//! AES-256-GCM for the files of the store, and the Windows account for its key.

use std::sync::Mutex;

use windows::Win32::Foundation::{ERROR_INVALID_DATA, HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::*;
use windows::core::{Error, Result};

const MAGIC: [u8; 3] = *b"ADL";
const VERSION: u8 = 1;
const NONCE: usize = 12;
const TAG: usize = 16;
const HEAD: usize = MAGIC.len() + 1 + NONCE;

pub type Secret = [u8; 32];

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    unsafe { BCryptGenRandom(None, &mut out, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok()? };
    Ok(out)
}

struct Handle(BCRYPT_KEY_HANDLE);

// Used only under the lock in `Key`.
unsafe impl Send for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { BCryptDestroyKey(self.0) };
    }
}

pub struct Key(Mutex<Handle>);

impl Key {
    pub fn new(secret: &Secret) -> Result<Self> {
        let mut key = BCRYPT_KEY_HANDLE::default();
        unsafe { BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut key, None, secret, 0).ok()? };
        Ok(Self(Mutex::new(Handle(key))))
    }

    /// File layout: magic, version, nonce, data, tag. `name` is checked too, so one
    /// file cannot take the place of another one.
    pub fn seal(&self, data: &[u8], name: &[u8]) -> Result<Vec<u8>> {
        let mut nonce = random::<NONCE>()?;
        let mut out = Vec::with_capacity(HEAD + data.len() + TAG);
        out.extend(MAGIC);
        out.push(VERSION);
        out.extend(nonce);
        out.resize(HEAD + data.len(), 0);
        let mut tag = [0u8; TAG];
        let info = cipher_info(&mut nonce, &mut tag, name);
        let mut len = 0;
        unsafe {
            let info = Some(&info as *const _ as *const _);
            let key = self.0.lock().unwrap();
            BCryptEncrypt(key.0, Some(data), info, None, Some(&mut out[HEAD..]), &mut len, BCRYPT_FLAGS(0)).ok()?;
        }
        out.extend(tag);
        Ok(out)
    }

    pub fn open(&self, file: &[u8], name: &[u8]) -> Result<Vec<u8>> {
        let bad = || Error::from(ERROR_INVALID_DATA);
        let body = file.strip_prefix(&MAGIC).and_then(|f| f.strip_prefix(&[VERSION])).ok_or_else(bad)?;
        let (nonce, body) = body.split_first_chunk::<NONCE>().ok_or_else(bad)?;
        let (data, tag) = body.split_last_chunk::<TAG>().ok_or_else(bad)?;
        let (mut nonce, mut tag) = (*nonce, *tag);
        let info = cipher_info(&mut nonce, &mut tag, name);
        let mut out = vec![0u8; data.len()];
        let mut len = 0;
        unsafe {
            let info = Some(&info as *const _ as *const _);
            let key = self.0.lock().unwrap();
            BCryptDecrypt(key.0, Some(data), info, None, Some(&mut out), &mut len, BCRYPT_FLAGS(0)).ok()?;
        }
        Ok(out)
    }
}

fn cipher_info(nonce: &mut [u8; NONCE], tag: &mut [u8; TAG], name: &[u8]) -> BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
    BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
        cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
        dwInfoVersion: 1,
        pbNonce: nonce.as_mut_ptr(),
        cbNonce: NONCE as u32,
        pbAuthData: name.as_ptr() as *mut u8,
        cbAuthData: name.len() as u32,
        pbTag: tag.as_mut_ptr(),
        cbTag: TAG as u32,
        ..Default::default()
    }
}

/// Only this Windows account on this PC can read the result.
pub fn protect(secret: &Secret) -> Result<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptProtectData(&blob(secret), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)? };
    Ok(take(out))
}

pub fn unprotect(data: &[u8]) -> Result<Secret> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptUnprotectData(&blob(data), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)? };
    take(out).try_into().map_err(|_| ERROR_INVALID_DATA.into())
}

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
}

fn take(from: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let data = std::slice::from_raw_parts(from.pbData, from.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(from.pbData as *mut _)));
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_damage() {
        let key = Key::new(&random().unwrap()).unwrap();
        for data in [&b""[..], b"x", "şifre".as_bytes(), &[7; 100_000]] {
            let file = key.seal(data, b"1").unwrap();
            assert_eq!(key.open(&file, b"1").unwrap(), data);
            assert_ne!(file, key.seal(data, b"1").unwrap(), "a nonce is used once");
            assert!(key.open(&file, b"2").is_err());
            for i in [0, 3, 4, HEAD, file.len() - 1] {
                let mut bad = file.clone();
                bad[i] ^= 1;
                assert!(key.open(&bad, b"1").is_err(), "{i}");
            }
            assert!(key.open(&file[..file.len() - 1], b"1").is_err());
        }
        assert!(key.open(b"", b"1").is_err() && key.open(b"ADL\x01", b"1").is_err());
        let other = Key::new(&random().unwrap()).unwrap();
        assert!(other.open(&key.seal(b"x", b"1").unwrap(), b"1").is_err());
    }

    #[test]
    fn the_account_protects_the_key() {
        let secret = random().unwrap();
        let file = protect(&secret).unwrap();
        assert!(!file.windows(32).any(|w| w == secret));
        assert_eq!(unprotect(&file).unwrap(), secret);
        assert!(unprotect(b"nonsense").is_err());
    }
}
