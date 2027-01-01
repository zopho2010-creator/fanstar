//! The programs of the server come as one packed file, with `server.json` beside it that says which version it is and its sum.
//! They are fetched only once somebody wants the server here.
use std::{
    cmp::Ordering,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use futures_util::StreamExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::place::{Place, Res, text};

/// Where they are published: an https address with `server.json` in it. Set when the client is built.
const PUBLISHED: Option<&str> = option_env!("FAN_RELEASES");
const LIST: &str = "server.json";

#[derive(Deserialize, Clone)]
pub struct Offer {
    pub version: String,
    file: String,
    sha256: String,
    size: u64,
}
impl Offer {
    /// Only plain names: they become names of files here.
    fn is_fine(&self) -> bool {
        let plain = |s: &str| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
        plain(&self.version) && plain(&self.file) && self.sha256.len() == 64
    }
}

#[derive(Clone)]
pub enum Source {
    Folder(PathBuf),
    Web(String),
}

/// `beside`: the folder the installer lay in. Whoever brought the packed file along needs no internet.
pub fn sources(place: &Place, beside: Option<&Path>) -> Vec<Source> {
    let folders = beside.map(ToOwned::to_owned).into_iter().chain([place.root.clone()]);
    let there = folders.filter(|f| f.join(LIST).is_file()).map(Source::Folder);
    let web = std::env::var("FAN_RELEASES").ok().or_else(|| PUBLISHED.map(ToOwned::to_owned));
    let web =
        web.map(|at| at.trim_end_matches('/').to_owned()).filter(|at| at.starts_with("https://") || at.starts_with("http://127.0.0.1:"));
    there.chain(web.map(Source::Web)).collect()
}

fn http() -> Res<reqwest::Client> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).read_timeout(Duration::from_secs(60)).build().map_err(text)
}

/// The newest version of all that can be reached.
pub async fn newest(sources: &[Source]) -> Res<(Source, Offer)> {
    if sources.is_empty() {
        return Err("没有找到服务器程序。请把服务器程序包和安装包放在同一个文件夹，再重新安装".into());
    }
    let (mut best, mut wrong): (Option<(Source, Offer)>, _) = (None, String::new());
    for source in sources {
        match offer(source).await {
            Ok(offer) if best.as_ref().is_none_or(|(_, b)| order(&offer.version, &b.version).is_gt()) => {
                best = Some((source.clone(), offer))
            }
            Ok(_) => {}
            Err(why) => wrong = why,
        }
    }
    best.ok_or(wrong)
}
async fn offer(source: &Source) -> Res<Offer> {
    let bytes = match source {
        Source::Folder(folder) => fs::read(folder.join(LIST)).map_err(text)?,
        Source::Web(at) => {
            let answer = http()?.get(format!("{at}/{LIST}")).timeout(Duration::from_secs(30)).send().await;
            let answer =
                answer.and_then(reqwest::Response::error_for_status).map_err(|_| "无法下载服务器程序，请检查网络后重试".to_owned())?;
            answer.bytes().await.map_err(text)?.to_vec()
        }
    };
    let offer: Offer = serde_json::from_slice(&bytes).map_err(|_| "服务器程序的说明文件不完整".to_owned())?;
    if offer.is_fine() { Ok(offer) } else { Err("服务器程序的说明文件不完整".into()) }
}

/// `1.10.0` comes after `1.9.2`.
pub fn order(a: &str, b: &str) -> Ordering {
    let numbers = |v: &str| v.split(['.', '-']).map(|n| n.parse().unwrap_or(0)).collect::<Vec<u64>>();
    numbers(a).cmp(&numbers(b))
}

/// Fetches it, compares the sum and unpacks it below `programs`. `told`: how far each of both is, in percent.
pub async fn install(place: &Place, (source, offer): &(Source, Offer), told: impl Fn(bool, u64) + Send + Sync + 'static) -> Res<PathBuf> {
    let folder = place.programs();
    let to = folder.join(&offer.version);
    if to.join("complete").exists() {
        return Ok(to);
    }
    fs::create_dir_all(&folder).map_err(text)?;
    let packed = folder.join("fetched.part");
    let sum = match source {
        Source::Folder(from) => copy(File::open(from.join(&offer.file)).map_err(text)?, &packed, offer.size, |p| told(false, p))?,
        Source::Web(at) => fetch(&format!("{at}/{}", offer.file), &packed, offer.size, |p| told(false, p)).await?,
    };
    if !sum.eq_ignore_ascii_case(&offer.sha256) {
        let _ = fs::remove_file(&packed);
        return Err("服务器程序校验失败，请重试".into());
    }
    told(false, 100);
    let part = folder.join(format!("{}.part", offer.version));
    let (from, into) = (packed.clone(), part.clone());
    tokio::task::spawn_blocking(move || unpack(&from, &into, |p| told(true, p))).await.map_err(text)??;
    if to.exists() {
        fs::remove_dir_all(&to).map_err(text)?; // one that was never complete
    }
    fs::write(part.join("complete"), "").map_err(text)?;
    rename(&part, &to)?;
    let _ = fs::remove_file(&packed);
    Ok(to)
}
/// Programs that look for viruses hold new files for a moment.
fn rename(from: &Path, to: &Path) -> Res<()> {
    for _ in 0..50 {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    fs::rename(from, to).map_err(text)
}

fn percent(part: u64, all: u64) -> u64 {
    (part * 100 / all.max(1)).min(100)
}
fn copy(mut from: File, to: &Path, size: u64, told: impl Fn(u64)) -> Res<String> {
    let (mut out, mut digest, mut done, mut buffer) = (File::create(to).map_err(text)?, Sha256::new(), 0u64, vec![0u8; 1 << 20]);
    loop {
        let read = io::Read::read(&mut from, &mut buffer).map_err(text)?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
        io::Write::write_all(&mut out, &buffer[..read]).map_err(text)?;
        done += read as u64;
        told(percent(done, size));
    }
    Ok(hex(digest))
}
async fn fetch(url: &str, to: &Path, size: u64, told: impl Fn(u64)) -> Res<String> {
    let broken = |e: reqwest::Error| format!("下载中断，请重试：{}", e.without_url());
    let answer = http()?.get(url).send().await.and_then(reqwest::Response::error_for_status).map_err(broken)?;
    let (mut out, mut digest, mut done) = (tokio::fs::File::create(to).await.map_err(text)?, Sha256::new(), 0u64);
    let mut chunks = answer.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(broken)?;
        digest.update(&chunk);
        out.write_all(&chunk).await.map_err(text)?;
        done += chunk.len() as u64;
        told(percent(done, size));
    }
    out.flush().await.map_err(text)?;
    Ok(hex(digest))
}
fn hex(digest: Sha256) -> String {
    digest.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
fn unpack(packed: &Path, to: &Path, told: impl Fn(u64)) -> Res<()> {
    if to.exists() {
        fs::remove_dir_all(to).map_err(text)?;
    }
    let broken = |_| "服务器程序包已损坏，请重试".to_owned();
    let mut all = zip::ZipArchive::new(File::open(packed).map_err(text)?).map_err(broken)?;
    let count = all.len();
    for i in 0..count {
        let mut entry = all.by_index(i).map_err(broken)?;
        let path = to.join(entry.enclosed_name().ok_or("服务器程序包已损坏，请重试")?);
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(text)?;
            continue;
        }
        fs::create_dir_all(path.parent().unwrap_or(to)).map_err(text)?;
        io::copy(&mut entry, &mut File::create(&path).map_err(text)?).map_err(text)?;
        told(percent(i as u64 + 1, count as u64));
    }
    Ok(())
}

/// What is neither in use nor the one before goes.
pub fn tidy(place: &Place, keep: &[&str]) {
    for entry in fs::read_dir(place.programs()).into_iter().flatten().flatten() {
        if entry.path().is_dir() && !keep.iter().any(|k| entry.file_name() == *k) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::place::tests::Temp;

    fn pack(folder: &Path, version: &str, files: &[(&str, &str)], sum: Option<&str>) {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(vec![]));
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let sum = sum.map_or_else(|| hex(Sha256::new_with_prefix(&bytes)), ToOwned::to_owned);
        fs::write(folder.join("s.zip"), &bytes).unwrap();
        let list = serde_json::json!({"version": version, "file": "s.zip", "sha256": sum, "size": bytes.len()});
        fs::write(folder.join(LIST), list.to_string()).unwrap();
    }

    #[tokio::test]
    async fn what_was_brought_along_is_unpacked_only_when_its_sum_is_right() {
        let (from, to) = (Temp::new(), Temp::new());
        let place = Place::new(Some(to.0.clone()));
        let source = [Source::Folder(from.0.clone())];
        pack(&from.0, "1.2.0", &[("web/index.html", "hi")], Some(&"0".repeat(64)));
        let found = newest(&source).await.unwrap();
        assert!(install(&place, &found, |_, _| {}).await.unwrap_err().contains("校验失败"));
        assert!(!place.programs().join("1.2.0").exists());

        pack(&from.0, "1.2.0", &[("web/index.html", "hi")], None);
        let found = newest(&source).await.unwrap();
        let there = install(&place, &found, |_, _| {}).await.unwrap();
        assert_eq!(fs::read_to_string(there.join("web/index.html")).unwrap(), "hi");
        assert_eq!(fs::read_dir(place.programs()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn nothing_is_written_outside_of_the_folder() {
        let (from, to) = (Temp::new(), Temp::new());
        pack(&from.0, "1.0.0", &[("../../evil.txt", "x")], None);
        let place = Place::new(Some(to.0.join("inner")));
        let found = newest(&[Source::Folder(from.0.clone())]).await.unwrap();
        let _ = install(&place, &found, |_, _| {}).await;
        assert!(!to.0.join("evil.txt").exists() && !to.0.join("inner/evil.txt").exists());
        pack(&from.0, "..", &[], None);
        assert!(newest(&[Source::Folder(from.0.clone())]).await.is_err());
    }

    #[test]
    fn versions_are_numbers() {
        assert!(order("1.10.0", "1.9.2").is_gt() && order("1.0.0", "1.0.0").is_eq() && order("1.0", "1.0.1").is_lt());
    }
}
