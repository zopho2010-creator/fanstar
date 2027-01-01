//! How a notice reaches a device: the browser's own service, or the service of the phone's maker. Each needs its own settings;
//! one without them is off and says so. Everything else about notices is the same for all of them, see the parent module.
use std::{collections::HashMap, fs, time::Duration};

use reqwest::{Client, RequestBuilder, header};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use web_push_native::{
    WebPushBuilder,
    jwt_simple::{
        algorithms::{ECDSAP256KeyPairLike, ES256KeyPair},
        claims::Claims,
    },
};

use crate::platform::{MINUTE, config::Config, now, sha256_hex};

/// A notice nobody could be told for this long is not worth telling any more.
pub const LIFE: i64 = 10 * MINUTE;

pub struct Apple {
    pub key: ES256KeyPair,
    pub team: String,
    pub app: String,
    pub url: String,
}
pub struct Huawei {
    pub app: String,
    pub secret: String,
    pub url: String,
    pub login_url: String,
}
pub struct Xiaomi {
    pub app: String,
    pub secret: String,
    pub url: String,
}

/// The services of phone makers this server has the keys for.
#[derive(Default)]
pub struct Vendors {
    pub apple: Option<Apple>,
    pub huawei: Option<Huawei>,
    pub xiaomi: Option<Xiaomi>,
}

impl Vendors {
    /// `get` reads a setting; one that is only half filled in stops the start instead of failing quietly later.
    pub fn load(get: &dyn Fn(&str, &str) -> String) -> Result<Self, String> {
        let all = |names: [&str; 4]| -> Result<Option<Vec<String>>, String> {
            let names: Vec<&str> = names.into_iter().filter(|n| !n.is_empty()).collect();
            let values: Vec<String> = names.iter().map(|name| get(name, "")).collect();
            if values.iter().all(String::is_empty) {
                return Ok(None);
            }
            if values.iter().any(String::is_empty) {
                return Err(format!("{} 要一起填写", names.join("、")));
            }
            Ok(Some(values))
        };
        let url = |name: &str, usual: &str| get(name, usual).trim_end_matches('/').to_owned();
        let apple = match all(["FAN_APPLE_KEY", "FAN_APPLE_KEY_ID", "FAN_APPLE_TEAM", "FAN_APPLE_APP"])?.as_deref() {
            Some([file, id, team, app]) => {
                let key = fs::read_to_string(file).map_err(|e| format!("FAN_APPLE_KEY 读不到：{e}"))?;
                let key = ES256KeyPair::from_pem(key.trim()).map_err(|_| "FAN_APPLE_KEY 不是苹果给的 .p8 文件")?.with_key_id(id);
                Some(Apple { key, team: team.clone(), app: app.clone(), url: url("FAN_APPLE_URL", "https://api.push.apple.com") })
            }
            _ => None,
        };
        let huawei = match all(["FAN_HUAWEI_APP", "FAN_HUAWEI_SECRET", "", ""])?.as_deref() {
            Some([app, secret]) => Some(Huawei {
                app: app.clone(),
                secret: secret.clone(),
                url: url("FAN_HUAWEI_URL", "https://push-api.cloud.huawei.com"),
                login_url: url("FAN_HUAWEI_LOGIN_URL", "https://oauth-login.cloud.huawei.com"),
            }),
            _ => None,
        };
        let xiaomi = match all(["FAN_XIAOMI_APP", "FAN_XIAOMI_SECRET", "", ""])?.as_deref() {
            Some([app, secret]) => {
                Some(Xiaomi { app: app.clone(), secret: secret.clone(), url: url("FAN_XIAOMI_URL", "https://api.xmpush.xiaomi.com") })
            }
            _ => None,
        };
        Ok(Self { apple, huawei, xiaomi })
    }

    /// `None`: there is no such kind of device.
    pub fn on(&self, kind: &str) -> Option<bool> {
        match kind {
            "web" => Some(true),
            "apple" => Some(self.apple.is_some()),
            "huawei" => Some(self.huawei.is_some()),
            "xiaomi" => Some(self.xiaomi.is_some()),
            _ => None,
        }
    }
    pub fn state(&self) -> Value {
        ["web", "apple", "huawei", "xiaomi"]
            .into_iter()
            .map(|kind| (kind.to_owned(), json!(self.on(kind) == Some(true))))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }
}

#[derive(Deserialize)]
pub struct Notice {
    pub title: String,
    pub text: String,
    pub open: String,
    pub tag: String,
}

/// What became of a notice.
#[derive(Debug, PartialEq, Eq)]
pub enum Sent {
    Done,
    /// This device takes no more notices.
    Gone,
    Later(String),
    Refused(String),
}

fn answered(status: u16, said: &str) -> Sent {
    let said = || format!("{status} {}", said.chars().take(200).collect::<String>());
    match status {
        200..=299 => Sent::Done,
        404 | 410 => Sent::Gone,
        429 | 500.. => Sent::Later(said()),
        _ => Sent::Refused(said()),
    }
}

/// Everything needed to send, with the short-lived passes of the services.
pub struct Senders {
    client: Client,
    passes: Mutex<HashMap<&'static str, (String, i64)>>,
}

impl Default for Senders {
    fn default() -> Self {
        let client = Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(15)).build();
        Self { client: client.unwrap_or_default(), passes: Mutex::default() }
    }
}

impl Senders {
    async fn ask(request: RequestBuilder) -> Result<(u16, String), Sent> {
        let failed = |e: reqwest::Error| Sent::Later(e.without_url().to_string());
        let response = request.send().await.map_err(failed)?;
        let status = response.status().as_u16();
        Ok((status, response.text().await.map_err(failed)?))
    }

    pub async fn send(&self, config: &Config, signer: &ES256KeyPair, kind: &str, address: &str, keys: &Value, notice: &Notice) -> Sent {
        let vendors = &config.vendors;
        let sent = match kind {
            "web" => self.web(config, signer, address, keys, notice).await,
            "apple" => match &vendors.apple {
                Some(apple) => self.apple(apple, address, notice).await,
                None => return Sent::Done,
            },
            "huawei" => match &vendors.huawei {
                Some(huawei) => self.huawei(huawei, address, notice).await,
                None => return Sent::Done,
            },
            "xiaomi" => match &vendors.xiaomi {
                Some(xiaomi) => self.xiaomi(xiaomi, address, notice).await,
                None => return Sent::Done,
            },
            _ => return Sent::Gone,
        };
        sent.unwrap_or_else(|problem| problem)
    }

    async fn web(&self, config: &Config, signer: &ES256KeyPair, address: &str, keys: &Value, n: &Notice) -> Result<Sent, Sent> {
        let refused = |what: &str| Sent::Refused(what.to_owned());
        let (key, auth) = super::parse_keys(keys).ok_or_else(|| refused("bad keys"))?;
        let payload = json!({"title": n.title, "text": n.text, "open": n.open, "tag": n.tag});
        let request = WebPushBuilder::new(address.parse().map_err(|_| refused("bad address"))?, key, auth)
            .with_vapid(signer, &config.push_contact)
            .build(payload.to_string())
            .map_err(|e| refused(&e.to_string()))?;
        let (parts, body) = request.into_parts();
        let mut out = self.client.post(address).body(body);
        for (name, value) in &parts.headers {
            out = out.header(name.as_str(), value.as_bytes());
        }
        let (status, said) = Self::ask(out).await?;
        Ok(answered(status, &said))
    }

    async fn apple(&self, to: &Apple, address: &str, n: &Notice) -> Result<Sent, Sent> {
        let mut passes = self.passes.lock().await;
        let pass = match passes.get("apple").filter(|(_, until)| *until > now()) {
            Some((pass, _)) => pass.clone(),
            None => {
                let claims =
                    Claims::create(web_push_native::jwt_simple::reexports::coarsetime::Duration::from_hours(1)).with_issuer(&to.team);
                let pass = to.key.sign(claims).map_err(|e| Sent::Refused(e.to_string()))?;
                passes.insert("apple", (pass.clone(), now() + 40 * MINUTE)); // not more often than every 20 minutes, not older than an hour
                pass
            }
        };
        drop(passes);
        let body = json!({"aps": {"alert": {"title": n.title, "body": n.text}, "sound": "default"}, "open": n.open});
        let request = self
            .client
            .post(format!("{}/3/device/{address}", to.url))
            .bearer_auth(pass)
            .header("apns-topic", &to.app)
            .header("apns-push-type", "alert")
            .header("apns-expiration", ((now() + LIFE) / 1000).to_string())
            // The services limit how long the mark may be that lets a notice replace an earlier one.
            .header("apns-collapse-id", &sha256_hex(&n.tag)[..32])
            .body(body.to_string());
        let (status, said) = Self::ask(request).await?;
        if status == 403 {
            self.passes.lock().await.remove("apple");
        }
        Ok(if status >= 400 && (said.contains("BadDeviceToken") || said.contains("DeviceTokenNotForTopic")) {
            Sent::Gone
        } else {
            answered(status, &said)
        })
    }

    async fn huawei(&self, to: &Huawei, address: &str, n: &Notice) -> Result<Sent, Sent> {
        let mut passes = self.passes.lock().await;
        let pass = match passes.get("huawei").filter(|(_, until)| *until > now()) {
            Some((pass, _)) => pass.clone(),
            None => {
                let ask = [("grant_type", "client_credentials"), ("client_id", &to.app), ("client_secret", &to.secret)];
                let (status, said) = Self::ask(self.client.post(format!("{}/oauth2/v3/token", to.login_url)).form(&ask)).await?;
                let answer: Value = serde_json::from_str(&said).unwrap_or_default();
                let Some(pass) = answer["access_token"].as_str() else { return Err(Sent::Later(format!("no pass: {status}"))) };
                let seconds = answer["expires_in"].as_i64().unwrap_or(600);
                passes.insert("huawei", (pass.to_owned(), now() + (seconds - 60) * 1000));
                pass.to_owned()
            }
        };
        drop(passes);
        let notification = json!({"title": n.title, "body": n.text, "tag": sha256_hex(&n.tag), "click_action": {"type": 3}});
        let android = json!({"urgency": "HIGH", "ttl": format!("{}s", LIFE / 1000), "notification": notification});
        let body = json!({"message": {"data": json!({"open": n.open}).to_string(), "android": android, "token": [address]}});
        let request = self.client.post(format!("{}/v1/{}/messages:send", to.url, to.app)).bearer_auth(pass);
        let (status, said) = Self::ask(request.header(header::CONTENT_TYPE, "application/json").body(body.to_string())).await?;
        let answer: Value = serde_json::from_str(&said).unwrap_or_default();
        Ok(match answer["code"].as_str().unwrap_or_default() {
            "80000000" => Sent::Done,
            "80300007" => Sent::Gone,
            "80200001" | "80200003" => {
                self.passes.lock().await.remove("huawei");
                Sent::Later("the pass is no longer good".into())
            }
            code if status < 300 => Sent::Refused(code.to_owned()),
            _ => answered(status, &said),
        })
    }

    async fn xiaomi(&self, to: &Xiaomi, address: &str, n: &Notice) -> Result<Sent, Sent> {
        let open = json!({"open": n.open}).to_string();
        let id = u32::from_str_radix(&sha256_hex(&n.tag)[..7], 16).unwrap_or(0).to_string();
        let life = LIFE.to_string();
        let form = [
            ("registration_id", address),
            ("restricted_package_name", &to.app),
            ("pass_through", "0"),
            ("notify_type", "-1"),
            ("notify_id", &id),
            ("title", &n.title),
            ("description", &n.text),
            ("payload", &open),
            ("time_to_live", &life),
        ];
        let request = self
            .client
            .post(format!("{}/v3/message/regid", to.url))
            .header(header::AUTHORIZATION, format!("key={}", to.secret))
            .form(&form);
        let (status, said) = Self::ask(request).await?;
        let answer: Value = serde_json::from_str(&said).unwrap_or_default();
        Ok(if status < 300 && answer["code"] != 0 { Sent::Refused(answer["code"].to_string()) } else { answered(status, &said) })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    };

    use axum::{Router, extract::State, http::StatusCode, routing::post};
    use tokio::net::TcpListener;

    use super::*;

    async fn serve(app: Router) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    fn notice() -> Notice {
        Notice { title: "标题".into(), text: "正文".into(), open: "/chat/c1".into(), tag: "t1".into() }
    }

    #[test]
    fn vendor_settings_must_be_complete() {
        let empty = Vendors::load(&|_, usual| usual.to_owned()).unwrap();
        assert_eq!(empty.on("web"), Some(true));
        assert_eq!(empty.on("apple"), Some(false));
        assert_eq!(empty.on("huawei"), Some(false));
        assert_eq!(empty.on("xiaomi"), Some(false));
        assert_eq!(empty.on("other"), None);
        assert!(Vendors::load(&|k, _| if k == "FAN_HUAWEI_APP" { "123".into() } else { String::new() }).is_err());
        assert!(Vendors::load(&|k, _| if k == "FAN_XIAOMI_SECRET" { "sec".into() } else { String::new() }).is_err());
        assert!(Vendors::load(&|k, _| if k == "FAN_APPLE_KEY" { "missing.p8".into() } else { String::new() }).is_err());
        let ok = Vendors::load(&|k, u| match k {
            "FAN_HUAWEI_APP" => "app".into(),
            "FAN_HUAWEI_SECRET" => "sec".into(),
            "FAN_XIAOMI_APP" => "pkg".into(),
            "FAN_XIAOMI_SECRET" => "xsec".into(),
            _ => u.to_owned(),
        })
        .unwrap();
        assert_eq!(ok.state(), json!({"web": true, "apple": false, "huawei": true, "xiaomi": true}));
    }

    #[tokio::test]
    async fn apple_huawei_and_xiaomi_send_and_handle_errors() {
        let senders = Senders::default();
        let n = notice();

        // Apple: 200 -> Done, 400 BadDeviceToken -> Gone, 403 -> Later/Refused and clears cached pass.
        let apns_hits = Arc::new(AtomicUsize::new(0));
        let apns = Router::new()
            .route(
                "/3/device/{token}",
                post(|axum::extract::Path(t): axum::extract::Path<String>, State(hits): State<Arc<AtomicUsize>>| async move {
                    hits.fetch_add(1, SeqCst);
                    match t.as_str() {
                        "ok" => (StatusCode::OK, "BadDeviceToken"), // 2xx must never be treated as Gone
                        "bad" => (StatusCode::BAD_REQUEST, r#"{"reason":"BadDeviceToken"}"#),
                        "unreg" => (StatusCode::GONE, r#"{"reason":"Unregistered"}"#),
                        "auth" => (StatusCode::FORBIDDEN, r#"{"reason":"ExpiredProviderToken"}"#),
                        _ => (StatusCode::TOO_MANY_REQUESTS, ""),
                    }
                }),
            )
            .with_state(apns_hits.clone());
        let apple = Apple {
            key: ES256KeyPair::generate().with_key_id("KID"),
            team: "TEAM".into(),
            app: "com.example.fan".into(),
            url: serve(apns).await,
        };
        assert_eq!(senders.apple(&apple, "ok", &n).await, Ok(Sent::Done));
        assert_eq!(senders.apple(&apple, "bad", &n).await, Ok(Sent::Gone));
        assert_eq!(senders.apple(&apple, "unreg", &n).await, Ok(Sent::Gone));
        assert!(matches!(senders.apple(&apple, "auth", &n).await, Ok(Sent::Refused(_))));
        assert!(senders.passes.lock().await.get("apple").is_none());
        assert!(matches!(senders.apple(&apple, "busy", &n).await, Ok(Sent::Later(_))));
        assert_eq!(apns_hits.load(SeqCst), 5);

        // Huawei: exchanges token once, handles 80000000 / 80300007 / 80200001.
        let hw_tokens = Arc::new(AtomicUsize::new(0));
        let hw = Router::new()
            .route(
                "/oauth2/v3/token",
                post(|State(c): State<Arc<AtomicUsize>>| async move {
                    c.fetch_add(1, SeqCst);
                    r#"{"access_token":"tok","expires_in":3600}"#
                }),
            )
            .route(
                "/v1/app1/messages:send",
                post(|body: String| async move {
                    if body.contains("gone") {
                        r#"{"code":"80300007"}"#
                    } else if body.contains("exp") {
                        r#"{"code":"80200001"}"#
                    } else {
                        r#"{"code":"80000000"}"#
                    }
                }),
            )
            .with_state(hw_tokens.clone());
        let hw_url = serve(hw).await;
        let huawei = Huawei { app: "app1".into(), secret: "sec".into(), url: hw_url.clone(), login_url: hw_url };
        assert_eq!(senders.huawei(&huawei, "ok", &n).await, Ok(Sent::Done));
        assert_eq!(senders.huawei(&huawei, "gone", &n).await, Ok(Sent::Gone));
        assert_eq!(hw_tokens.load(SeqCst), 1);
        assert!(matches!(senders.huawei(&huawei, "exp", &n).await, Ok(Sent::Later(_))));
        assert!(senders.passes.lock().await.get("huawei").is_none());

        // Xiaomi: code 0 -> Done, non-zero -> Refused, 429 -> Later.
        let xm = Router::new().route(
            "/v3/message/regid",
            post(|body: String| async move {
                if body.contains("bad") {
                    (StatusCode::OK, r#"{"code":20301}"#)
                } else if body.contains("busy") {
                    (StatusCode::TOO_MANY_REQUESTS, r#"{}"#)
                } else {
                    (StatusCode::OK, r#"{"code":0}"#)
                }
            }),
        );
        let xiaomi = Xiaomi { app: "com.example.fan".into(), secret: "xsec".into(), url: serve(xm).await };
        assert_eq!(senders.xiaomi(&xiaomi, "ok", &n).await, Ok(Sent::Done));
        assert_eq!(senders.xiaomi(&xiaomi, "bad", &n).await, Ok(Sent::Refused("20301".into())));
        assert!(matches!(senders.xiaomi(&xiaomi, "busy", &n).await, Ok(Sent::Later(_))));
    }
}
