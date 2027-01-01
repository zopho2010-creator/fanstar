//! Where this program keeps things, and the credential that makes it this computer.
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub type Res<T> = Result<T, String>;
pub fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// `config.json`: written when this computer is paired, so that later starts need no arguments.
/// Extra keys (such as user-defined `"acp"` harnesses) are preserved on rewrite.
#[derive(Default, Serialize, Deserialize)]
struct Config {
    #[serde(default)]
    server: String,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

pub struct Setup {
    /// Without a slash at the end.
    pub server: String,
    pub name: String,
    pub data: PathBuf,
}

pub fn home() -> PathBuf {
    env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")).map(PathBuf::from).unwrap_or_default()
}

pub fn random_hex(bytes: usize) -> Res<String> {
    let mut raw = vec![0; bytes];
    getrandom::fill(&mut raw).map_err(text)?;
    Ok(hex(&raw))
}
pub fn hex(raw: &[u8]) -> String {
    raw.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn sha256(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

/// Write beside it first: after a power cut there is the old file or the new one, never half of one.
pub fn write_whole(path: &Path, data: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    let _ = fs::remove_file(&new);
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    // For nobody else on this computer: the credential is among what is written here.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&new)?;
    io::Write::write_all(&mut file, data)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&new, path)
}
/// A folder only this user can look into. (On Windows the folder of the user already is one.)
pub fn private(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    #[cfg(unix)]
    fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

impl Setup {
    /// `fan-host [--server URL] [--name NAME] [--data FOLDER]`
    pub fn read(args: &[String]) -> Res<Self> {
        let given = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
        let default = env::var_os("LOCALAPPDATA").map_or_else(|| home().join(".local/share"), PathBuf::from).join("fan-host");
        let data = given("--data").map_or(default, PathBuf::from);
        private(&data).map_err(|e| format!("不能使用文件夹 {}：{e}", data.display()))?;
        let data = plain(&fs::canonicalize(&data).map_err(text)?);
        let file = data.join("config.json");
        let kept = fs::read_to_string(&file).ok().filter(|t| !t.trim().is_empty());
        let config = kept.map(|t| serde_json::from_str::<Config>(t.trim_start_matches('\u{feff}')));
        if let (Some(Err(e)), None) = (&config, given("--server")) {
            return Err(format!("{} 格式有误：{e}", file.display()));
        }
        if let Some(Err(_)) = &config {
            fs::rename(&file, data.join("config.broken.json")).map_err(text)?; // somebody may have written much into it
        }
        let mut config = config.and_then(Result::ok).unwrap_or_default();
        if let Some(server) = given("--server") {
            server.trim_end_matches('/').clone_into(&mut config.server);
            write_whole(&file, &serde_json::to_vec_pretty(&config).map_err(text)?).map_err(text)?;
        }
        let allowed = reqwest::Url::parse(&config.server).is_ok_and(|u| {
            u.username().is_empty()
                && u.password().is_none()
                && (u.scheme() == "https" || (u.scheme() == "http" && matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))))
        });
        if !allowed {
            return Err("请写明繁星的网址：fan-host --server https://…（只有本机可以用 http）".into());
        }
        let name = given("--name")
            .or_else(|| env::var("COMPUTERNAME").ok())
            .or_else(|| fs::read_to_string("/etc/hostname").ok().map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| "我的电脑".into());
        crate::harness::set_config_dir(&data);
        Ok(Self { server: config.server, name, data })
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}/api/machine/{path}", self.server)
    }

    /// Which computer this is, whatever it is called and however often the program is installed: from the number the system has for
    /// itself, which is not told. The same computer is another one for another server, and for another user of it.
    pub fn device(&self) -> Option<String> {
        let own = crate::proc::system_id()?;
        Some(sha256(format!("fan-device\n{own}\n{}\n{}", self.server, self.data.display()).as_bytes()))
    }
    fn credential_file(&self) -> PathBuf {
        self.data.join("credential")
    }
    /// The secret of this computer, made at the first start. The gateway only ever gets its hash before it is paired.
    pub fn credential(&self) -> Res<String> {
        if let Ok(kept) = fs::read(self.credential_file()) {
            return String::from_utf8(vault::open(&kept)?).map_err(text);
        }
        let secret = random_hex(32)?;
        write_whole(&self.credential_file(), &vault::close(secret.as_bytes())?).map_err(text)?;
        Ok(secret)
    }
    pub fn forget_credential(&self) {
        let _ = fs::remove_file(self.credential_file());
        let _ = fs::remove_file(self.data.join("paired"));
    }
    /// Whether the gateway has ever accepted this credential: afterwards "unknown" means removed, not new.
    pub fn is_paired(&self) -> bool {
        self.data.join("paired").exists()
    }
    pub fn set_paired(&self) {
        let _ = fs::write(self.data.join("paired"), b"");
    }

    /// A folder below this program's own, from a path the gateway sent.
    pub fn own(&self, path: &str) -> Res<PathBuf> {
        let fine = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
        let parts: Vec<&str> = path.split('/').collect();
        if parts.first() != Some(&"bots") || !parts.iter().all(|p| fine(p)) {
            return Err(format!("奇怪的文件夹：{path}"));
        }
        Ok(parts.iter().fold(self.data.clone(), |folder, part| folder.join(part)))
    }
}

/// Windows writes real paths as `\\?\C:\…`, which other programs do not understand.
pub fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path.to_owned(),
    }
}

/// Only this Windows user on this computer can open what is closed here.
#[cfg(windows)]
mod vault {
    use std::{ptr, slice};

    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
    };

    use super::Res;

    fn through(data: &[u8], open: bool) -> Res<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
        // SAFETY: `input` outlives the call, which does not change it; `out` is copied before it is freed.
        unsafe {
            let (no, f) = (ptr::null(), CRYPTPROTECT_UI_FORBIDDEN);
            let ok = if open {
                CryptUnprotectData(&input, ptr::null_mut(), no, no.cast(), no.cast(), f, &mut out)
            } else {
                CryptProtectData(&input, ptr::null(), no, no.cast(), no.cast(), f, &mut out)
            };
            if ok == 0 {
                return Err("无法读取这台电脑的凭据，仅保存凭据的 Windows 用户可以打开".into());
            }
            let copy = slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData.cast());
            Ok(copy)
        }
    }
    pub fn close(data: &[u8]) -> Res<Vec<u8>> {
        through(data, false)
    }
    pub fn open(data: &[u8]) -> Res<Vec<u8>> {
        through(data, true)
    }
}
/// Elsewhere there is nothing like it without a desktop, so it is a file only this user can read (`write_whole`), as SSH keys are.
#[cfg(not(windows))]
mod vault {
    use super::Res;
    pub fn close(data: &[u8]) -> Res<Vec<u8>> {
        Ok(data.to_vec())
    }
    pub fn open(data: &[u8]) -> Res<Vec<u8>> {
        Ok(data.to_vec())
    }
}

/// What another program of this user has put into the credential store of Windows under this name. Never written, only read.
#[cfg(windows)]
pub fn credential(name: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW};
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `name` ends with a zero and outlives the call; what is found is copied before it is freed.
    unsafe {
        if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 {
            return None;
        }
        let (at, size) = ((*found).CredentialBlob, (*found).CredentialBlobSize as usize);
        let copy = if at.is_null() { vec![] } else { std::slice::from_raw_parts(at, size).to_vec() };
        CredFree(found.cast());
        Some(copy)
    }
}
#[cfg(not(windows))]
pub fn credential(_name: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_credential_is_kept_but_not_readable() {
        let data = env::temp_dir().join(format!("fan-setup-{}", random_hex(4).unwrap()));
        fs::create_dir_all(&data).unwrap();
        let setup = Setup { server: "http://localhost".into(), name: "x".into(), data: data.clone() };
        let secret = setup.credential().unwrap();
        assert_eq!(setup.credential().unwrap(), secret);
        #[cfg(windows)]
        assert!(!fs::read(setup.credential_file()).unwrap().windows(16).any(|w| w == &secret.as_bytes()[..16]));
        for wrong in ["../x", "bots/../x", "C:/x", "bots//x", "x/y", "bots/a b"] {
            assert!(setup.own(wrong).is_err(), "{wrong}");
        }
        assert_eq!(setup.own("bots/b_1/work").unwrap(), data.join("bots").join("b_1").join("work"));
        let args = |server: &str| vec!["--data".into(), data.to_string_lossy().into(), "--server".into(), server.into()];
        assert!(Setup::read(&args("https://fan.example")).is_ok());
        assert!(Setup::read(&args("http://localhost:8800")).is_ok());
        assert!(Setup::read(&args("http://127.0.0.1:8800")).is_ok());
        assert!(Setup::read(&args("http://[::1]:8800")).is_ok());
        for bad in [
            "http://localhost.attacker.example",
            "http://127.0.0.1.attacker.example",
            "http://localhost@attacker.example",
            "http://example.com",
        ] {
            assert!(Setup::read(&args(bad)).is_err(), "{bad}");
        }
        // Rewriting --server keeps user-configured "acp" entries intact.
        let custom = r#"{"server":"https://old.example","acp":[{"id":"my-cli","command":"my-cli","args":["acp"]}]}"#;
        fs::write(data.join("config.json"), custom).unwrap();
        let setup = Setup::read(&args("https://new.example")).unwrap();
        assert_eq!(setup.server, "https://new.example");
        let saved: Value = serde_json::from_str(&fs::read_to_string(data.join("config.json")).unwrap()).unwrap();
        assert_eq!(saved["server"], "https://new.example");
        assert_eq!(saved["acp"][0]["id"], "my-cli");
        // With a slip in it nothing is lost: it says so, and a new address is written beside it.
        fs::write(data.join("config.json"), &custom[..custom.len() - 2]).unwrap();
        assert!(Setup::read(&["--data".into(), data.to_string_lossy().into()]).err().unwrap().contains("格式有误"));
        Setup::read(&args("https://new.example")).unwrap();
        assert_eq!(fs::read_to_string(data.join("config.broken.json")).unwrap(), custom[..custom.len() - 2]);
        fs::remove_dir_all(data).unwrap();
    }
}
