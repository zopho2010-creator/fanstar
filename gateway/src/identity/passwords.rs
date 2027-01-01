//! Password hashes: scrypt, with the parameters stored next to each hash so they can be raised later. PBKDF2 hashes come from the
//! old project; the first login that is right replaces them.
use base64::{Engine, engine::general_purpose::STANDARD};
use scrypt::{Params, scrypt};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;

use crate::platform::{Fail, Res, ids::random};

const LOG_N: u8 = 15;
static SLOTS: Semaphore = Semaphore::const_new(2); // each takes 32 MB while it runs

async fn hash(kind: &str, password: String, salt: Vec<u8>, params: &[u32]) -> Res<[u8; 32]> {
    let scrypts = match (kind, params) {
        ("scrypt", &[log_n, r, p]) => Some(Params::new(log_n as u8, r, p, 32).map_err(Fail::broken)?),
        ("pbkdf2", [_]) => None,
        _ => return Err(Fail::broken("unknown password hash")),
    };
    let rounds = params[0];
    let _slot = SLOTS.acquire().await.map_err(Fail::broken)?;
    tokio::task::spawn_blocking(move || {
        let mut out = [0; 32];
        match scrypts {
            Some(params) => scrypt(password.as_bytes(), &salt, &params, &mut out).map_err(Fail::broken)?,
            None => pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, rounds, &mut out),
        }
        Ok(out)
    })
    .await
    .map_err(Fail::broken)?
}

pub async fn make(password: &str) -> Res<String> {
    let salt = random::<16>();
    let digest = hash("scrypt", password.to_owned(), salt.to_vec(), &[LOG_N.into(), 8, 1]).await?;
    Ok(format!("scrypt${LOG_N},8,1${}${}", STANDARD.encode(salt), STANDARD.encode(digest)))
}

/// Without a stored hash (no such user) it takes as long and says no.
pub async fn matches(password: &str, stored: Option<&str>) -> Res<bool> {
    let nobody = format!("scrypt${LOG_N},8,1${}${}", STANDARD.encode([0; 16]), STANDARD.encode([0; 32]));
    let mut fields = stored.unwrap_or(&nobody).split('$');
    let mut next = || fields.next().unwrap_or_default();
    let kind = next();
    let params: Vec<u32> = next().split(',').filter_map(|n| n.parse().ok()).collect();
    let salt = STANDARD.decode(next()).map_err(Fail::broken)?;
    let digest = STANDARD.decode(next()).map_err(Fail::broken)?;
    let got = hash(kind, password.to_owned(), salt, &params).await?;
    Ok(bool::from(got.ct_eq(&digest)) && stored.is_some())
}

/// Made with something weaker than what `make` uses now.
pub fn is_old(stored: &str) -> bool {
    !stored.starts_with(&format!("scrypt${LOG_N},"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn knows_its_own_hashes_and_those_of_the_old_project() {
        let made = make("secret").await.unwrap();
        assert!(matches("secret", Some(&made)).await.unwrap() && !matches("other", Some(&made)).await.unwrap() && !is_old(&made));
        // hashlib.pbkdf2_hmac("sha256", b"secret", b"salt", 1000)
        let old = "pbkdf2$1000$c2FsdA==$qN+JnzxPIE2WfgrWPAkph8EAVeuwF7PZ0ordIY1Peq0=";
        assert!(matches("secret", Some(old)).await.unwrap() && !matches("other", Some(old)).await.unwrap() && is_old(old));
        assert!(!matches("secret", None).await.unwrap());
        assert!(matches("secret", Some("pbkdf2$x$y$z")).await.is_err());
    }
}
