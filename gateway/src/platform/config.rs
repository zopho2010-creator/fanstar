//! Settings come only from environment variables; a .env file in the folder it runs in fills in missing ones.
use std::{collections::HashMap, env, fs, net::IpAddr, path::PathBuf};

use super::push::Vendors;

pub struct Config {
    pub database_url: String,
    /// Database connections this gateway may open.
    pub connections: u32,
    pub data_dir: PathBuf,
    pub web_dist: PathBuf,
    /// Folders with what a computer or phone downloads (tools/pack.ps1 makes them). What several have comes from the first.
    pub host_dist: Vec<PathBuf>,
    /// Other addresses the page may be served from.
    pub origins: Vec<String>,
    /// Where the pages inside an app come from. They sign in with a token, never with a cookie.
    pub app_origins: Vec<String>,
    /// Where a newer app is to be had, for iPhones and for Android; empty when nowhere.
    pub app_downloads: [String; 2],
    /// Only these may say which address a request came from.
    pub proxies: Vec<IpAddr>,
    /// Who runs this server, for the push services (a mailto: or https: address).
    pub push_contact: String,
    /// Push addresses must be on one of these hosts, so nobody can make the server call others.
    pub push_hosts: Vec<String>,
    /// The notice services of phone makers, for apps.
    pub vendors: Vendors,
    /// What secrets in the database are encrypted with. Without it a key is made and kept in the data folder.
    pub secret_key: Option<String>,
    /// Model APIs may be on these hosts (`name` or `name:port`) although they are not on the public internet.
    pub api_hosts: Vec<String>,
    /// How many minutes the clock of Bots without a computer is ahead of UTC.
    pub clock: i16,
    /// The program that looks after this server, where there is one: its address on this computer, and what it knows us by.
    pub keeper: Option<(String, String)>,
    /// Whoever has it may make the first account, as long as there is none.
    pub setup_key: Option<String>,
    /// Test-only switch allowing loopback HTTP fetches for mock market/repository servers. Never enable in production.
    pub allow_private_market_fetch: bool,
    /// Test-only override for the GitHub tarball base URL (used only together with `allow_private_market_fetch`).
    pub market_github_base: Option<String>,
}

const PUSH_HOSTS: &str = "fcm.googleapis.com,updates.push.services.mozilla.com,.notify.windows.com,web.push.apple.com";

const APP_ORIGINS: &str = "capacitor://localhost,https://localhost";

fn is_public(origin: &str) -> bool {
    origin.starts_with("https://") && !origin.contains("localhost")
}

/// Apple refuses every notice whose sender is at `localhost`. The address of the pages says as well who runs this.
fn contact(given: String, origins: &[String]) -> String {
    Some(given)
        .filter(|g| !g.is_empty())
        .or_else(|| origins.iter().find(|o| is_public(o)).cloned())
        .unwrap_or_else(|| "mailto:admin@localhost".into())
}

/// One that is written wrongly would be left out without a word, and everybody behind it would count as one visitor.
fn proxies(given: &[String]) -> Result<Vec<IpAddr>, String> {
    given.iter().map(|v| v.parse().map_err(|_| format!("FAN_PROXIES 只能填 IP 地址，用逗号分开；“{v}”不是"))).collect()
}

impl Config {
    /// Where others open the pages, when that is known.
    pub fn address(&self) -> Option<&str> {
        self.origins.iter().map(String::as_str).find(|o| is_public(o))
    }

    /// Where one of the files handed out lies.
    pub fn handed_out(&self, name: &str) -> Option<PathBuf> {
        self.host_dist.iter().map(|folder| folder.join(name)).find(|path| path.is_file())
    }

    pub fn load() -> Result<Self, String> {
        let file: HashMap<String, String> = fs::read_to_string(".env")
            .unwrap_or_default()
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .filter_map(|line| line.split_once('='))
            .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
            .collect();
        let get = |name: &str, default: &str| env::var(name).ok().or_else(|| file.get(name).cloned()).unwrap_or_else(|| default.to_owned());
        let list = |name: &str, default: &str| -> Vec<String> {
            get(name, default).split(',').map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()).collect()
        };
        let database_url = get("FAN_DATABASE_URL", "");
        if database_url.is_empty() {
            return Err("缺少 FAN_DATABASE_URL，见 .env.example".into());
        }
        let origins = list("FAN_ORIGINS", "");
        Ok(Self {
            database_url,
            connections: get("FAN_DATABASE_CONNECTIONS", "20").parse().map_err(|_| "FAN_DATABASE_CONNECTIONS 不是数字")?,
            data_dir: get("FAN_DATA_DIR", "data").into(),
            web_dist: get("FAN_WEB_DIST", "web/dist").into(),
            host_dist: list("FAN_HOST_DIST", "host/dist").into_iter().map(PathBuf::from).collect(),
            app_origins: list("FAN_APP_ORIGINS", APP_ORIGINS),
            app_downloads: ["FAN_APP_IOS", "FAN_APP_ANDROID"].map(|name| get(name, "")),
            proxies: proxies(&list("FAN_PROXIES", ""))?,
            push_contact: contact(get("FAN_PUSH_CONTACT", ""), &origins),
            origins,
            push_hosts: list("FAN_PUSH_HOSTS", PUSH_HOSTS),
            vendors: Vendors::load(&get)?,
            secret_key: Some(get("FAN_SECRET_KEY", "")).filter(|k| !k.is_empty()),
            api_hosts: list("FAN_API_HOSTS", "").iter().map(|h| h.to_lowercase()).collect(),
            clock: get("FAN_CLOCK", "480").parse().ok().filter(|m: &i16| m.abs() <= 18 * 60).ok_or("FAN_CLOCK 应是和 UTC 差的分钟数")?,
            keeper: Some((get("FAN_KEEPER", ""), get("FAN_KEEPER_KEY", ""))).filter(|(at, key)| !at.is_empty() && !key.is_empty()),
            setup_key: Some(get("FAN_SETUP_KEY", "")).filter(|k| k.len() >= 20),
            allow_private_market_fetch: get("FAN_TEST_ALLOW_PRIVATE_FETCH", "") == "1",
            market_github_base: Some(get("FAN_TEST_MARKET_GITHUB_BASE", "")).filter(|v| !v.is_empty()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{contact, proxies};

    #[test]
    fn a_proxy_that_is_no_address_is_told() {
        let of = |v: &[&str]| proxies(&v.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert_eq!(of(&["127.0.0.1", "::1"]).unwrap().len(), 2);
        for wrong in ["172.30.77.0/24", "caddy"] {
            assert!(of(&[wrong]).unwrap_err().contains(wrong));
        }
    }

    #[test]
    fn notices_come_from_an_address_that_apple_takes() {
        let origins = ["http://10.0.0.2:8800", "https://localhost:8443", "https://fan.example.com"].map(String::from);
        assert_eq!(contact(String::new(), &origins), "https://fan.example.com");
        assert_eq!(contact("mailto:me@example.com".into(), &origins), "mailto:me@example.com");
        assert_eq!(contact(String::new(), &origins[..2]), "mailto:admin@localhost");
    }
}
