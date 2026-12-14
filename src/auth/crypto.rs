use super::{Error, Result};
use aes_gcm::{Aes256Gcm, KeyInit, aead::Aead};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use rand::{RngCore, rngs::OsRng};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use totp_rs::{Algorithm, Secret, TOTP};

static PASSWORD_WORK: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

pub fn digest(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}

pub async fn hash(password: String) -> Result<String> {
    let permit = PASSWORD_WORK.acquire().await.map_err(|_| Error::Internal)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        Argon2::default()
            .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
            .map(|hash| hash.to_string())
            .map_err(|_| Error::Internal)
    })
    .await
    .map_err(|_| Error::Internal)?
}

pub async fn verify(password: String, hash: String) -> Result<bool> {
    let permit = PASSWORD_WORK.try_acquire().map_err(|_| Error::Limited)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let hash = PasswordHash::new(&hash).map_err(|_| Error::Internal)?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok())
    })
    .await
    .map_err(|_| Error::Internal)?
}

pub fn seal(key: &[u8; 32], secret: &[u8]) -> Result<Vec<u8>> {
    let nonce = random::<12>();
    let encrypted = Aes256Gcm::new(key.into())
        .encrypt((&nonce).into(), secret)
        .map_err(|_| Error::Internal)?;
    Ok([nonce.as_slice(), &encrypted].concat())
}

pub fn open(key: &[u8; 32], blob: &[u8]) -> Result<Vec<u8>> {
    let (nonce, encrypted) = blob.split_first_chunk::<12>().ok_or(Error::Internal)?;
    Aes256Gcm::new(key.into())
        .decrypt(nonce.into(), encrypted)
        .map_err(|_| Error::Internal)
}

pub fn encoded(secret: Vec<u8>) -> String {
    Secret::Raw(secret).to_encoded().to_string()
}

pub fn totp_step(secret: Vec<u8>, code: &str, last: i64) -> Result<Option<i64>> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Internal)?
        .as_secs();
    let totp = TOTP::new(Algorithm::SHA1, 6, 0, 30, secret).map_err(|_| Error::Internal)?;
    for step in [now / 30, now.saturating_sub(30) / 30, now / 30 + 1] {
        if step as i64 > last && totp.check(code, step * 30) {
            return Ok(Some(step as i64));
        }
    }
    Ok(None)
}
