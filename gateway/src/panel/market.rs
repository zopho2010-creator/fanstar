//! Market helpers: categories, permissions diff, image sniffing, safe HTTPS fetching, and safe tar.gz unpacking.
use std::{
    collections::BTreeSet,
    io::Read,
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use flate2::read::GzDecoder;
use reqwest::{Url, header};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Manifest;
use crate::platform::{Fail, Res, config::Config, net::is_public};

pub const MAX_SHOTS: i64 = 6;
pub const MAX_SHOT_BYTES: u64 = 5 << 20;
pub const MAX_FETCH_INDEX_BYTES: usize = 2 << 20;
pub const MAX_FETCH_BUNDLE_BYTES: usize = 3 << 20;
pub const MAX_FETCH_TAR_BYTES: usize = 4 << 20;
const MAX_UNPACK_BYTES: usize = 8 << 20;
const MAX_TAR_FILE_BYTES: usize = 2 << 20;
const MAX_TAR_ENTRIES: usize = 100;
const MAX_REDIRECTS: usize = 3;

pub const CATEGORIES: [(&str, &str); 6] =
    [("productivity", "效率"), ("life", "生活"), ("social", "社交"), ("creative", "创作"), ("dev", "开发"), ("other", "其他")];

pub const REPORT_REASONS: [(&str, &str); 6] = [
    ("malicious", "恶意代码"),
    ("privacy", "侵犯隐私"),
    ("spam", "垃圾信息"),
    ("copyright", "版权问题"),
    ("broken", "严重故障"),
    ("other", "其他原因"),
];

pub fn categories() -> Vec<Value> {
    CATEGORIES.iter().map(|(id, name)| json!({"id": id, "name": name})).collect()
}

pub fn check_category(cat: &str) -> Res<&'static str> {
    CATEGORIES.iter().find(|(id, _)| *id == cat).map(|(id, _)| *id).ok_or_else(|| Fail::new(422, "bad_category", "没有这个分类"))
}

pub fn check_report_reason(reason: &str) -> Res<&'static str> {
    REPORT_REASONS.iter().find(|(id, _)| *id == reason).map(|(id, _)| *id).ok_or_else(|| Fail::new(422, "bad_reason", "举报原因无效"))
}

pub fn search_text(name: &str, about: &str, summary: &str, category: &str) -> String {
    format!("{name} {about} {summary} {category}").to_lowercase()
}

pub fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.trim().to_lowercase().chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Permissions and external hosts requested by `new` that were not in `old`.
pub fn added_permits(old: &Manifest, new: &Manifest) -> (Vec<String>, Vec<String>) {
    let perms = new.permissions.difference(&old.permissions).cloned().collect();
    let hosts = new.hosts.difference(&old.hosts).cloned().collect();
    (perms, hosts)
}

/// Error returned when an update needs explicit confirmation for newly added permissions or hosts.
pub fn permissions_changed(perms: Vec<String>, hosts: Vec<String>) -> Fail {
    let mut fail = Fail::new(409, "permissions_changed", "新版本需要更多权限，请确认后再更新");
    fail.detail = Some(json!({"added_permissions": perms, "added_hosts": hosts}).to_string());
    fail
}

/// Verify image magic bytes so uploaded screenshots match their declared MIME type.
pub fn verify_image(mime: &str, head: &[u8]) -> bool {
    match mime {
        "image/png" => head.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => head.len() >= 3 && head[0] == 0xFF && head[1] == 0xD8 && head[2] == 0xFF,
        "image/gif" => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
        "image/webp" => head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP",
        "image/avif" => {
            head.len() >= 12 && &head[4..8] == b"ftyp" && (&head[8..12] == b"avif" || &head[8..12] == b"avis" || &head[8..12] == b"mif1")
        }
        _ => false,
    }
}

pub fn check_reason_text(text: &str, max_chars: usize, required: bool) -> Res<String> {
    let trimmed = text.trim();
    if required && trimmed.is_empty() {
        return Err(Fail::new(422, "invalid", "请填写原因"));
    }
    if trimmed.chars().count() > max_chars {
        return Err(Fail::new(422, "invalid", format!("说明不能超过 {max_chars} 个字")));
    }
    Ok(trimmed.to_owned())
}

// ---- export / import format

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Origin {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ExportedFile {
    pub fan: i64,
    pub manifest: Manifest,
    pub html: String,
    #[serde(default)]
    pub origin: Option<Origin>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IndexItem {
    pub id: String,
    pub version: i64,
    pub name: String,
    pub icon: String,
    pub color: i32,
    pub category: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub permissions: BTreeSet<String>,
    #[serde(default)]
    pub hosts: BTreeSet<String>,
    #[serde(default)]
    pub users: i64,
    pub url: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MarketIndex {
    pub fan: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub items: Vec<IndexItem>,
}

fn bad_url(msg: impl Into<String>) -> Fail {
    Fail::new(400, "bad_url", msg)
}

async fn check_and_resolve(config: &Config, raw: &str) -> Res<(Url, Vec<SocketAddr>)> {
    let url = Url::parse(raw.trim()).map_err(|_| bad_url("网址格式不对"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(bad_url("网址不能包含账户或密码"));
    }
    let host = url.host_str().ok_or_else(|| bad_url("网址缺少域名"))?.to_owned();
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let port = url.port_or_known_default().ok_or_else(|| bad_url("网址协议不支持"))?;
    let allow_test_loopback =
        config.allow_private_market_fetch && (bare == "127.0.0.1" || bare == "::1" || bare.eq_ignore_ascii_case("localhost"));

    match url.scheme() {
        "https" => {}
        "http" if allow_test_loopback => {}
        _ => return Err(bad_url("只支持 https 网址")),
    }

    let addrs: Vec<SocketAddr> = if let Ok(ip) = bare.parse::<IpAddr>() {
        vec![SocketAddr::new(ip, port)]
    } else {
        tokio::net::lookup_host((bare, port)).await.map_err(|_| Fail::new(502, "fetch_failed", "找不到这个网址"))?.collect()
    };
    if addrs.is_empty() {
        return Err(Fail::new(502, "fetch_failed", "找不到这个网址"));
    }
    for addr in &addrs {
        let ip = addr.ip();
        if allow_test_loopback && ip.is_loopback() {
            continue;
        }
        if !is_public(ip) {
            return Err(bad_url("不能访问内网、本机或保留地址"));
        }
    }
    Ok((url, addrs))
}

/// Fetch an external URL safely: HTTPS only, rejects private/loopback/reserved IPs (after DNS resolution),
/// pins resolved addresses to prevent DNS rebinding, re-validates every redirect (max 3), and caps time and size.
pub async fn safe_fetch(config: &Config, start_url: &str, max_bytes: usize) -> Res<(Url, Vec<u8>)> {
    let mut current = start_url.trim().to_owned();
    for hop in 0..=MAX_REDIRECTS {
        let (url, addrs) = check_and_resolve(config, &current).await?;
        let host = url.host_str().unwrap_or_default().trim_start_matches('[').trim_end_matches(']').to_owned();
        // Not by way of a proxy: it would look up the name itself.
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .resolve_to_addrs(&host, &addrs)
            .build()
            .map_err(Fail::broken)?;
        let mut resp = client
            .get(url.clone())
            .header(header::USER_AGENT, "fan-market/1.0")
            .send()
            .await
            .map_err(|e| Fail::new(502, "fetch_failed", if e.is_timeout() { "访问超时" } else { "无法下载这个网址" }))?;
        if resp.status().is_redirection() {
            if hop == MAX_REDIRECTS {
                return Err(Fail::new(400, "too_many_redirects", "跳转次数太多"));
            }
            let location = resp
                .headers()
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| Fail::new(502, "fetch_failed", "跳转地址无效"))?;
            let next = url.join(location).map_err(|_| bad_url("跳转地址无效"))?;
            current = next.to_string();
            continue;
        }
        if !resp.status().is_success() {
            return Err(Fail::new(502, "fetch_failed", format!("对方返回了错误（{}）", resp.status().as_u16())));
        }
        if let Some(len) = resp.content_length()
            && len as usize > max_bytes
        {
            return Err(Fail::new(413, "too_large", "文件过大"));
        }
        let mut out = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|_| Fail::new(502, "fetch_failed", "下载中断"))? {
            if out.len() + chunk.len() > max_bytes {
                return Err(Fail::new(413, "too_large", "文件过大"));
            }
            out.extend_from_slice(&chunk);
        }
        return Ok((url, out));
    }
    Err(Fail::new(400, "too_many_redirects", "跳转次数太多"))
}

// ---- GitHub URL parsing and safe POSIX ustar tar.gz unpacking

fn good_segment(s: &str, allow_slash: bool) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.contains("..")
        && !s.contains('\\')
        && !s.contains('\0')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.' || (allow_slash && b == b'/'))
}

pub fn parse_github_url(raw: &str) -> Res<(String, String)> {
    let url = Url::parse(raw.trim()).map_err(|_| bad_url("GitHub 仓库地址不对"))?;
    if url.scheme() != "https" || !matches!(url.host_str(), Some("github.com") | Some("www.github.com")) {
        return Err(bad_url("只支持 https://github.com/作者/仓库 格式的公开仓库"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(bad_url("仓库地址不能包含账户或密码"));
    }
    let parts: Vec<&str> = url.path_segments().map(|s| s.filter(|p| !p.is_empty()).collect()).unwrap_or_default();
    if parts.len() != 2 {
        return Err(bad_url("请填完整的 GitHub 仓库地址：https://github.com/作者/仓库"));
    }
    let owner = parts[0];
    let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if !good_segment(owner, false) || !good_segment(repo, false) {
        return Err(bad_url("仓库名称不合法"));
    }
    Ok((owner.to_owned(), repo.to_owned()))
}

pub fn github_tarball_url(config: &Config, owner: &str, repo: &str, git_ref: Option<&str>) -> Res<String> {
    let git_ref = git_ref.map(str::trim).filter(|r| !r.is_empty()).unwrap_or("HEAD");
    if git_ref.len() > 100 || !good_segment(git_ref, true) || git_ref.starts_with('/') || git_ref.ends_with('/') {
        return Err(bad_url("分支或标签名称不合法"));
    }
    let base = config.market_github_base.as_deref().filter(|_| config.allow_private_market_fetch).unwrap_or("https://codeload.github.com");
    Ok(format!("{}/{owner}/{repo}/tar.gz/{git_ref}", base.trim_end_matches('/')))
}

pub fn normalize_subpath(raw: Option<&str>) -> Res<String> {
    let s = raw.unwrap_or_default().trim().replace('\\', "/");
    let s = s.trim_matches('/');
    if s.is_empty() {
        return Ok(String::new());
    }
    if s.len() > 200 || s.contains('\0') || s.contains(':') {
        return Err(bad_url("子目录路径不合法"));
    }
    for part in s.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.chars().any(char::is_control) {
            return Err(bad_url("子目录路径不能包含 .. 或特殊字符"));
        }
    }
    Ok(s.to_owned())
}

fn cstr(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

fn parse_octal(field: &[u8]) -> Res<usize> {
    let text = cstr(field);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    usize::from_str_radix(trimmed, 8).map_err(|_| Fail::new(422, "bad_archive", "压缩包格式不对"))
}

fn safe_tar_path(raw: &str) -> Res<String> {
    if raw.contains('\0') || raw.contains('\\') || raw.contains(':') || raw.starts_with('/') {
        return Err(Fail::new(422, "bad_archive", "压缩包里有不安全的路径"));
    }
    let mut parts = Vec::new();
    for part in raw.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.chars().any(char::is_control) {
            return Err(Fail::new(422, "bad_archive", "压缩包里有不安全的路径"));
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

/// Decompress and parse a tar.gz strictly: no links/devices, no path traversal, bounded size and entry count.
pub fn unpack_component_tarball(gz: &[u8], subpath: &str) -> Res<(Manifest, String, Option<String>)> {
    let decoder = GzDecoder::new(gz);
    let mut limited = decoder.take((MAX_UNPACK_BYTES + 1) as u64);
    let mut tar = Vec::new();
    limited.read_to_end(&mut tar).map_err(|_| Fail::new(422, "bad_archive", "压缩包解压失败"))?;
    if tar.len() > MAX_UNPACK_BYTES {
        return Err(Fail::new(413, "too_large", "压缩包解压后超过 8 MB"));
    }
    if tar.len() < 512 {
        return Err(Fail::new(422, "bad_archive", "压缩包是空的或损坏"));
    }

    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut offset = 0usize;
    let mut entries = 0usize;
    let mut pax_path: Option<String> = None;

    while offset + 512 <= tar.len() {
        let header = &tar[offset..offset + 512];
        offset += 512;
        if header.iter().all(|&b| b == 0) {
            break;
        }
        entries += 1;
        if entries > MAX_TAR_ENTRIES {
            return Err(Fail::new(422, "bad_archive", "压缩包里的文件太多"));
        }
        let size = parse_octal(&header[124..136])?;
        let typeflag = header[156];
        let name = if let Some(p) = pax_path.take() {
            p
        } else {
            let prefix = cstr(&header[345..500]);
            let base = cstr(&header[0..100]);
            if prefix.is_empty() { base } else { format!("{prefix}/{base}") }
        };
        let end = offset.checked_add(size).filter(|&e| e <= tar.len()).ok_or_else(|| Fail::new(422, "bad_archive", "压缩包内容截断"))?;
        let next = offset
            .checked_add(size.div_ceil(512) * 512)
            .filter(|&e| e <= tar.len())
            .ok_or_else(|| Fail::new(422, "bad_archive", "压缩包内容截断"))?;
        let data = &tar[offset..end];
        offset = next;

        // Ignore PAX extended metadata headers used by GitHub tarballs (`pax_global_header`, per-file path).
        match typeflag {
            b'g' => continue,
            b'x' => {
                for line in String::from_utf8_lossy(data).lines() {
                    if let Some((_, rest)) = line.split_once(' ')
                        && let Some(p) = rest.strip_prefix("path=")
                    {
                        pax_path = Some(p.to_owned());
                    }
                }
                continue;
            }
            b'5' => {
                let _ = safe_tar_path(&name)?;
                continue;
            }
            0 | b'0' => {
                if size > MAX_TAR_FILE_BYTES {
                    return Err(Fail::new(413, "too_large", "压缩包里有单个文件超过 2 MB"));
                }
                let path = safe_tar_path(&name)?;
                if !path.is_empty() {
                    files.push((path, data.to_vec()));
                }
            }
            _ => return Err(Fail::new(422, "bad_archive", "压缩包里包含不支持的文件类型（如链接或设备）")),
        }
    }

    if files.is_empty() {
        return Err(Fail::new(422, "bad_archive", "压缩包里没有找到插件文件"));
    }

    // Strip the single top-level directory that GitHub tarballs wrap everything in.
    let first_root = files[0].0.split('/').next().unwrap_or_default().to_owned();
    let strip_root = !first_root.is_empty() && files.iter().all(|(p, _)| p.split('/').next() == Some(first_root.as_str()));
    let relative =
        |path: &str| -> String { if strip_root { path.split_once('/').map_or("", |(_, rest)| rest).to_owned() } else { path.to_owned() } };

    let want = |name: &str| if subpath.is_empty() { name.to_owned() } else { format!("{subpath}/{name}") };
    let find = |target: &str| files.iter().find(|(p, _)| relative(p) == target).map(|(_, bytes)| bytes.as_slice());

    let manifest_bytes = find(&want("manifest.json")).ok_or_else(|| Fail::new(422, "bad_component", "仓库里没有找到 manifest.json"))?;
    let html_bytes = find(&want("index.html")).ok_or_else(|| Fail::new(422, "bad_component", "仓库里没有找到 index.html"))?;
    let manifest: Manifest =
        serde_json::from_slice(manifest_bytes).map_err(|_| Fail::new(422, "bad_component", "manifest.json 格式不对"))?;
    let html = String::from_utf8(html_bytes.to_vec()).map_err(|_| Fail::new(422, "bad_component", "index.html 必须是 UTF-8 文本"))?;
    let license = find(&want("LICENSE"))
        .or_else(|| find("LICENSE"))
        .and_then(|b| std::str::from_utf8(b).ok())
        .and_then(|t| t.lines().map(str::trim).find(|l| !l.is_empty()))
        .map(|l| l.chars().take(100).collect::<String>());
    Ok((manifest, html, license))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;

    fn make_tar_gz(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for &(name, typeflag, data) in entries {
            let mut h = [0u8; 512];
            let nb = name.as_bytes();
            h[..nb.len()].copy_from_slice(nb);
            let sz = format!("{:011o}\0", data.len());
            h[124..136].copy_from_slice(sz.as_bytes());
            h[156] = typeflag;
            h[257..263].copy_from_slice(b"ustar\0");
            tar.extend_from_slice(&h);
            tar.extend_from_slice(data);
            let pad = (512 - (data.len() % 512)) % 512;
            tar.extend(std::iter::repeat_n(0u8, pad));
        }
        tar.extend([0u8; 1024]);
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&tar).unwrap();
        enc.finish().unwrap()
    }

    #[test]
    fn forbidden_ip_checks() {
        for bad in [
            "0.0.0.0",
            "10.0.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.5.4",
            "192.0.2.1",
            "192.168.1.1",
            "198.18.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
        ] {
            assert!(!is_public(bad.parse().unwrap()), "should forbid {bad}");
        }
        for good in ["1.1.1.1", "8.8.8.8", "140.82.121.4", "2606:4700:4700::1111"] {
            assert!(is_public(good.parse().unwrap()), "should allow {good}");
        }
    }

    #[test]
    fn tarball_security() {
        let m = br#"{"name":"T","icon":"star","collections":{"a":{"title":"t","fields":{"t":{"type":"text"}}}}}"#;
        let ok = make_tar_gz(&[("repo-main/manifest.json", b'0', m), ("repo-main/index.html", b'0', b"<b>hi</b>")]);
        let (manifest, html, _) = unpack_component_tarball(&ok, "").unwrap();
        assert_eq!(manifest.name, "T");
        assert_eq!(html, "<b>hi</b>");

        let traversal = make_tar_gz(&[("repo-main/../evil", b'0', b"bad")]);
        assert!(unpack_component_tarball(&traversal, "").is_err());

        let symlink = make_tar_gz(&[("repo-main/manifest.json", b'2', b"")]);
        assert!(unpack_component_tarball(&symlink, "").is_err());
    }

    #[test]
    fn magic_bytes_verify() {
        assert!(verify_image("image/png", b"\x89PNG\r\n\x1a\nxxxx"));
        assert!(!verify_image("image/png", b"<html>"));
        assert!(verify_image("image/jpeg", b"\xff\xd8\xff\xe0"));
        assert!(verify_image("image/gif", b"GIF89a..."));
        assert!(verify_image("image/webp", b"RIFF1234WEBP"));
        assert!(verify_image("image/avif", b"\x00\x00\x00\x1cftypavif"));
    }
}
