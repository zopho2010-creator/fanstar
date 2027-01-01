//! `irm https://…/install | iex`: the script that puts the program for computers onto one, and the files it fetches.
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
    routing::get,
};

use crate::{
    machines::pack,
    platform::{App, Fail, Res, not_found},
};

const SCRIPT: &str = include_str!("install.ps1");
const SH_SCRIPT: &str = include_str!("../../pages/install.sh");
/// The script checks each against the sum it was given with the script itself.
const FILES: [&str; 4] = ["fan-host.exe", "fan-watch.exe", "package.json", "package-lock.json"];

pub fn routes() -> Router<App> {
    Router::new()
        .route("/install", get(script))
        .route("/install.sh", get(sh_script))
        .route("/install/windows", get(installer))
        .route("/install/android", get(apk))
        .route("/install/{name}", get(file))
}

/// The address this was asked at goes into the script, so it may only look like one.
pub fn origin(headers: &HeaderMap) -> Option<String> {
    let host = headers.get(header::HOST)?.to_str().ok()?;
    let fine = !host.is_empty() && host.len() < 254 && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c));
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    let here = ["127.0.0.1", "localhost", "[::1]"].contains(&name);
    // The program itself refuses anything but https, except on the same computer.
    fine.then(|| format!("{}://{host}", if here { "http" } else { "https" }))
}

async fn script(State(app): State<App>, headers: HeaderMap) -> Res<Response> {
    let Some(origin) = origin(&headers) else { return Err(Fail::new(400, "invalid", "地址无效")) };
    let mut sums = String::new();
    for (name, sum) in pack::files(&app, "windows").await?.into_iter().filter(|(name, _)| FILES.contains(name)) {
        sums += &format!("'{name}' = '{}'; ", sum.to_uppercase());
    }
    let script = SCRIPT.replace("{{origin}}", &origin).replace("{{sums}}", sums.trim_end_matches("; "));
    Ok(([(header::CONTENT_TYPE, "text/plain; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], script).into_response())
}

fn render_sh(origin: &str, files: &[(&str, String)]) -> Res<String> {
    let mut lines = Vec::with_capacity(files.len());
    for (name, sum) in files {
        let var = match *name {
            "fan-host" => "SUM_FAN_HOST",
            "fan-watch" => "SUM_FAN_WATCH",
            "package.json" => "SUM_PACKAGE_JSON",
            "package-lock.json" => "SUM_PACKAGE_LOCK_JSON",
            _ => continue,
        };
        if sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err(Fail::new(500, "bad_sum", "校验值格式不正确"));
        }
        lines.push(format!("{var}='{sum}'"));
    }
    if lines.len() != 4 {
        return Err(Fail::new(503, "not_packed", "服务器暂未提供适用于该电脑的程序"));
    }
    Ok(SH_SCRIPT.replace("{{origin}}", origin).replace("# {{sums}}", &lines.join("\n")))
}

async fn sh_script(State(app): State<App>, headers: HeaderMap) -> Res<Response> {
    let Some(origin) = origin(&headers) else { return Err(Fail::new(400, "invalid", "地址无效")) };
    let files = pack::files(&app, "linux").await?;
    let script = render_sh(&origin, &files)?;
    Ok(([(header::CONTENT_TYPE, "text/plain; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], script).into_response())
}

/// The file is named after this server, so the program knows where it belongs without asking.
async fn installer(State(app): State<App>, headers: HeaderMap) -> Res<Response> {
    let Some(origin) = origin(&headers) else { return Err(Fail::new(400, "invalid", "地址无效")) };
    // Fetched on the server itself, it is most likely meant for another computer.
    let origin = app.config.address().filter(|_| origin.starts_with("http://")).map_or(origin.clone(), ToOwned::to_owned);
    let there = pack::windows(&app).await.ok_or_else(|| Fail::new(404, "not_packed", "服务器暂未提供 Windows 客户端"))?;
    hand_out(&there, "application/octet-stream", &installer_name(&origin)).await
}
async fn apk(State(app): State<App>) -> Res<Response> {
    let there = pack::android(&app).await.ok_or_else(|| Fail::new(404, "not_packed", "服务器暂未提供安卓客户端"))?;
    hand_out(&there, "application/vnd.android.package-archive", &format!("fanstar-{}.apk", there.version)).await
}
async fn hand_out(client: &pack::Client, kind: &str, name: &str) -> Res<Response> {
    let name = [(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))];
    Ok((name, send(&client.path, kind).await?).into_response())
}
/// As it is read, never all of it at once: these are large, and anybody may ask for them.
async fn send(path: &std::path::Path, kind: &str) -> Res<Response> {
    let file = tokio::fs::File::open(path).await.map_err(Fail::broken)?;
    let size = file.metadata().await.map_err(Fail::broken)?.len();
    let headers = [
        (header::CONTENT_TYPE, kind.to_owned()),
        (header::CONTENT_LENGTH, size.to_string()),
        (header::CACHE_CONTROL, "no-cache".to_owned()),
    ];
    Ok((headers, axum::body::Body::from_stream(tokio_util::io::ReaderStream::new(file))).into_response())
}
/// `Fanstar-Setup@host_port.exe`. An address in brackets has signs no file may have: then the program asks.
fn installer_name(origin: &str) -> String {
    let host = origin.split_once("://").map_or(origin, |(_, host)| host);
    if host.contains('[') { "Fanstar-Setup.exe".into() } else { format!("Fanstar-Setup@{}.exe", host.replace(':', "_")) }
}

async fn file(State(app): State<App>, Path(name): Path<String>) -> Res<Response> {
    if !pack::is_handed_out(&name) {
        return Err(not_found());
    }
    send(&pack::place(&app, &name).ok_or_else(not_found)?, "application/octet-stream").await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_address_goes_into_the_script() {
        let of = |host: &str| origin(&HeaderMap::from_iter([(header::HOST, host.parse().unwrap())]));
        assert_eq!(of("fan.example.com").unwrap(), "https://fan.example.com");
        assert_eq!(of("127.0.0.1:8800").unwrap(), "http://127.0.0.1:8800");
        assert_eq!(of("localhost.example.com").unwrap(), "https://localhost.example.com");
        for wrong in ["x'; calc; '", "a b", "$(calc)", "a/b"] {
            assert!(of(wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn the_installer_is_named_after_its_server() {
        assert_eq!(installer_name("https://fan.example.com"), "Fanstar-Setup@fan.example.com.exe");
        assert_eq!(installer_name("http://127.0.0.1:8800"), "Fanstar-Setup@127.0.0.1_8800.exe");
        assert_eq!(installer_name("http://[::1]:8800"), "Fanstar-Setup.exe");
    }

    #[test]
    fn renders_linux_install_script_with_verified_hashes() {
        let sum = "a".repeat(64);
        let files = vec![
            ("fan-host", sum.clone()),
            ("fan-watch", "b".repeat(64)),
            ("package.json", "c".repeat(64)),
            ("package-lock.json", "d".repeat(64)),
        ];
        let rendered = render_sh("https://fan.example.com", &files).unwrap();
        assert!(!rendered.contains("{{origin}}"));
        assert!(!rendered.contains("{{sums}}"));
        assert!(rendered.contains("DEFAULT_ORIGIN='https://fan.example.com'"));
        // Once it also stood in the check for a script nobody filled in, which then refused every real one.
        assert_eq!(rendered.matches("https://fan.example.com").count(), 1);
        assert!(rendered.contains(&format!("SUM_FAN_HOST='{sum}'")));
        assert!(rendered.contains(&format!("SUM_FAN_WATCH='{}'", "b".repeat(64))));
        assert!(render_sh("https://fan.example.com", &[("fan-host", "bad'; id".into())]).is_err());
        let _router: Router<App> = routes();
    }
}
