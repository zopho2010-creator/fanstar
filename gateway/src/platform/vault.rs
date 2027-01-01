//! Secrets that have to be read again, such as the key of a model API: encrypted in the database, the master key outside it.
//! The master key is FAN_SECRET_KEY, or a file made at the first start beside the uploaded files.
use std::{fs, io, io::Write, path::Path, sync::Arc};

use aes_gcm::{
    Aes256Gcm,
    aead::{Aead, KeyInit, Payload},
};
use sha2::{Digest, Sha256};

use super::{Fail, Res, ids, token};

const NONCE: usize = 12;

#[derive(Clone)]
pub struct Vault(Arc<Aes256Gcm>);

impl Vault {
    pub fn open(data: &Path, given: Option<&str>) -> io::Result<Self> {
        let text = match given {
            Some(text) if text.len() < 32 => return Err(io::Error::other("FAN_SECRET_KEY 至少要 32 个字符")),
            Some(text) => text.to_owned(),
            None => kept(&data.join("secret.key"))?,
        };
        let cipher = Aes256Gcm::new_from_slice(&Sha256::digest(text.as_bytes())).map_err(io::Error::other)?;
        Ok(Self(Arc::new(cipher)))
    }

    /// `about` is what it belongs to: moved to another row it does not open.
    pub fn seal(&self, secret: &str, about: &str) -> Res<Vec<u8>> {
        let nonce = ids::random::<NONCE>();
        let payload = Payload { msg: secret.as_bytes(), aad: about.as_bytes() };
        let sealed = self.0.encrypt(&nonce.into(), payload).map_err(|_| Fail::broken("a secret cannot be encrypted"))?;
        Ok([&nonce[..], &sealed].concat())
    }
    pub fn read(&self, sealed: &[u8], about: &str) -> Res<String> {
        let lost = || Fail::new(409, "secret_lost", "服务器主密钥已更换，请重新填写密钥");
        let (nonce, sealed) = sealed.split_first_chunk::<NONCE>().ok_or_else(lost)?;
        let secret = self.0.decrypt(&(*nonce).into(), Payload { msg: sealed, aad: about.as_bytes() }).map_err(|_| lost())?;
        String::from_utf8(secret).map_err(|_| lost())
    }
}

/// Several gateways may start at once: the file appears whole or not at all, and the first one wins.
fn kept(path: &Path) -> io::Result<String> {
    let read = || fs::read_to_string(path).map(|t| t.trim().to_owned());
    if let Err(error) = read() {
        if error.kind() != io::ErrorKind::NotFound {
            return Err(error);
        }
        let own = path.with_extension(ids::new_id("k"));
        let mut options = fs::File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&own)?;
        writeln!(file, "{}", token())?;
        file.sync_all()?;
        let linked = fs::hard_link(&own, path);
        let _ = fs::remove_file(&own);
        if let Err(error) = linked
            && !path.exists()
        {
            return Err(error);
        }
    }
    let text = read()?;
    if text.len() < 32 { Err(io::Error::other(format!("{} 已损坏", path.display()))) } else { Ok(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_opens_only_where_it_belongs() {
        let folder = std::env::temp_dir().join(ids::new_id("vault"));
        fs::create_dir_all(&folder).unwrap();
        let (one, two) = (Vault::open(&folder, None).unwrap(), Vault::open(&folder, None).unwrap());
        let sealed = one.seal("sk-1", "api_1").unwrap();
        assert!(!sealed.windows(4).any(|w| w == b"sk-1") && sealed != one.seal("sk-1", "api_1").unwrap());
        assert_eq!(two.read(&sealed, "api_1").unwrap(), "sk-1");
        assert!(two.read(&sealed, "api_2").is_err());
        assert!(Vault::open(&folder, Some(&"x".repeat(32))).unwrap().read(&sealed, "api_1").is_err());
        assert!(Vault::open(&folder, Some("short")).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
