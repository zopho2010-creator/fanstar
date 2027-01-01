//! Ids any server can make on its own: 48 bits of time, then 80 random bits. They sort by time and cannot be guessed.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

pub const MINUTE: i64 = 60_000;
pub const DAY: i64 = 86_400_000;
const DIGITS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system gives random numbers");
    bytes
}

pub fn new_id(prefix: &str) -> String {
    let mut bytes = [0u8; 16];
    bytes[..6].copy_from_slice(&now().to_be_bytes()[2..]);
    bytes[6..].copy_from_slice(&random::<10>());
    let value = u128::from_be_bytes(bytes);
    let digits = (0..26).rev().map(|i| DIGITS[(value >> (i * 5)) as usize & 31] as char);
    format!("{prefix}_{}", digits.collect::<String>())
}

/// A secret of 32 random bytes. Only its hash is ever stored.
pub fn token() -> String {
    URL_SAFE_NO_PAD.encode(random::<32>())
}

/// Eight characters a person can read aloud: no 0/O, 1/I/L.
pub fn short_code() -> String {
    const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ2";
    random::<8>().iter().map(|b| LETTERS[(b % 31) as usize] as char).collect()
}

/// What is stored of such a code, however it was typed.
pub fn code_hash(code: &str) -> String {
    sha256_hex(&code.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase())
}

pub fn sha256_hex(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn ids_sort_by_time_and_differ() {
        let ids: Vec<String> = (0..500).map(|_| super::new_id("m")).collect();
        assert!(ids.iter().all(|id| id.len() == 28 && id[..12] <= *super::new_id("m")));
        assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(), 500);
    }
}
