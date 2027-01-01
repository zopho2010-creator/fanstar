//! What a Bot sends to a chat stays on this computer, as it was in that moment. The gateway keeps only a small picture of a
//! picture, and passes the file on to whoever opens it.
use std::{
    collections::HashSet,
    fs,
    io::{Cursor, Read, Seek, SeekFrom, Write},
    path::Path,
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use fan_protocol::{HostError, Picture, tools_token};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, codecs::jpeg::JpegEncoder};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    files::PIECE,
    git::fail,
    runs::Host,
    setup::{random_hex, sha256},
};

const MOST: u64 = 200 << 20;
/// The longest side of what is shown while the computer is away.
const SMALL: u32 = 1000;
const PICTURES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// Makes the copy and says what it is. `held` is how the gateway asks for it later.
pub fn keep(data: &Path, file: &Path) -> Result<Value, String> {
    let name = named(file);
    if fs::metadata(file).is_ok_and(|info| info.is_dir()) {
        return Err(format!("{name} 不是文件，文件夹请先压缩"));
    }
    keep_open(data, &name, fs::File::open(file).map_err(|e| format!("无法打开 {name}：{e}"))?)
}
pub fn named(file: &Path) -> String {
    file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}
pub fn keep_open(data: &Path, name: &str, mut file: fs::File) -> Result<Value, String> {
    let info = file.metadata().map_err(|e| format!("无法打开 {name}：{e}"))?;
    if !info.is_file() {
        return Err(format!("{name} 不是文件，文件夹请先压缩"));
    }
    if info.len() > MOST {
        return Err(format!("{name} 超过 200 MB"));
    }
    take(data, name, &mut file)
}

pub fn take(data: &Path, name: &str, from: &mut dyn Read) -> Result<Value, String> {
    let broken = |e: std::io::Error| format!("无法保存 {name}：{e}");
    let held = format!("s_{}", random_hex(16)?);
    let folder = data.join("sent");
    fs::create_dir_all(&folder).map_err(broken)?;
    let path = folder.join(&held);
    let copied = (|| {
        let (mut out, mut digest, mut size, mut piece) = (fs::File::create(&path)?, Sha256::new(), 0u64, vec![0; 1 << 20]);
        loop {
            let n = from.read(&mut piece)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            if size > MOST {
                return Err(std::io::Error::other("超过 200 MB"));
            }
            digest.update(&piece[..n]);
            out.write_all(&piece[..n])?;
        }
        out.sync_all()?;
        Ok((size, digest.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>()))
    })();
    let (size, sum) = match copied {
        Ok((0, _)) => {
            drop_one(data, &held);
            return Err(format!("{name} 是空文件"));
        }
        Ok(done) => done,
        Err(error) => {
            drop_one(data, &held);
            return Err(broken(error));
        }
    };
    let mime = mime_guess::from_path(name).first_raw().unwrap_or("application/octet-stream");
    let small = if PICTURES.contains(&mime) { shrink(&path) } else { None };
    // What is no picture, whatever its name says, is a file like any other.
    let mime = if small.is_none() && mime.starts_with("image/") { "application/octet-stream" } else { mime };
    let (width, height, preview) = small.map_or((None, None, None), |(w, h, p)| (Some(w), Some(h), Some(STANDARD.encode(p))));
    Ok(json!({"held": held, "name": name, "mime": mime, "size": size, "sha256": sum, "width": width, "height": height, "preview": preview}))
}

/// A picture a step looked at, to be shown there. It is not sent, so nothing small is made of it.
pub fn look(data: &Path, picture: &[u8]) -> Option<Picture> {
    let reader = ImageReader::new(Cursor::new(picture)).with_guessed_format().ok()?;
    let mime = reader.format()?.to_mime_type();
    let (width, height) = reader.into_dimensions().ok().filter(|_| PICTURES.contains(&mime))?;
    let (folder, held) = (data.join("sent"), format!("s_{}", random_hex(16).ok()?));
    fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join(&held), picture)).ok()?;
    Some(Picture { held, mime: mime.into(), width, height })
}

fn shrink(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(20_000), Some(20_000), Some(256 << 20));
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().ok()?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(turned);
    let (width, height) = (picture.width(), picture.height());
    if width.max(height) > SMALL {
        picture = picture.thumbnail(SMALL, SMALL);
    }
    // JPEG knows nothing transparent: that becomes white, not black.
    let mut flat = picture.into_rgba8();
    for p in flat.pixels_mut() {
        let a = u32::from(p.0[3]);
        for c in &mut p.0[..3] {
            *c = ((u32::from(*c) * a + 255 * (255 - a)) / 255) as u8;
        }
    }
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, 78).encode_image(&DynamicImage::ImageRgba8(flat).into_rgb8()).ok()?;
    Some((width, height, out.into_inner()))
}

fn known(held: &str) -> bool {
    held.strip_prefix("s_").is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}
pub fn drop_one(data: &Path, held: &str) {
    if known(held) {
        let _ = fs::remove_file(data.join("sent").join(held));
    }
}

/// A piece of it. The copy never changes, so there is nothing to compare.
pub fn read(data: &Path, held: &str, from: u64) -> Result<Value, HostError> {
    let gone = |detail: String| fail("not_found", "电脑上的文件已不存在", detail);
    if !known(held) {
        return Err(gone(String::new()));
    }
    let mut file = fs::File::open(data.join("sent").join(held)).map_err(|e| gone(e.to_string()))?;
    let size = file.metadata().map_err(|e| gone(e.to_string()))?.len();
    let mut out = Vec::new();
    file.seek(SeekFrom::Start(from)).and_then(|_| file.take(PIECE).read_to_end(&mut out)).map_err(|e| gone(e.to_string()))?;
    Ok(json!({"size": size, "data": STANDARD.encode(out)}))
}

/// Copies no message has any more. A new one may not be in the list yet.
pub fn tidy(data: &Path, wanted: &HashSet<String>, old: Duration) -> usize {
    let is_old = |e: &fs::DirEntry| e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d >= old));
    let names = fs::read_dir(data.join("sent")).into_iter().flatten().flatten().filter(is_old);
    let gone: Vec<String> =
        names.map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| known(n) && !wanted.contains(n)).collect();
    gone.iter().for_each(|held| drop_one(data, held));
    gone.len()
}

impl Host {
    /// A picture the Harness made itself, without asking for a tool of fan.
    pub async fn send_picture(&self, session_id: &str, data: Vec<u8>, mime: &str) -> Result<(), String> {
        let ending = mime.strip_prefix("image/").unwrap_or("png").replace("jpeg", "jpg");
        let (folder, name) = (self.setup.data.clone(), format!("图片.{ending}"));
        let about = tokio::task::spawn_blocking(move || take(&folder, &name, &mut &data[..])).await.map_err(|e| e.to_string())??;
        let key = format!("{session_id}.{}", tools_token(&sha256(self.secret.as_bytes()), session_id));
        let mut args = about.clone();
        args["inside"] = json!(true);
        let request = self.http.post(self.setup.url("tools/file_send")).bearer_auth(key).timeout(Duration::from_secs(60)).json(&args);
        let answer = request.send().await.map_err(|e| e.without_url().to_string())?;
        if answer.status().is_success() {
            return Ok(());
        }
        if answer.status().is_client_error() {
            drop_one(&self.setup.data, about["held"].as_str().unwrap_or_default());
        }
        Err(answer.text().await.unwrap_or_default())
    }

    /// Once a day: the copies that no message has any more go.
    pub async fn tidy_sent(self: std::sync::Arc<Self>) {
        loop {
            tokio::time::sleep(Duration::from_secs(10 * 60)).await;
            let request = self.http.get(self.setup.url("sent")).bearer_auth(&self.secret).timeout(Duration::from_secs(60));
            let list = async { request.send().await?.error_for_status()?.json::<HashSet<String>>().await }.await;
            match list {
                Ok(wanted) => {
                    let data = self.setup.data.clone();
                    let tidying = move || tidy(&data, &wanted, Duration::from_secs(24 * 3600));
                    let gone = tokio::task::spawn_blocking(tidying).await.unwrap_or_default();
                    if gone > 0 {
                        tracing::info!("{gone} sent files are in no message any more");
                    }
                    tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
                }
                Err(error) => tracing::debug!("{}", error.without_url()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_stays_as_it_was() {
        let root = std::env::temp_dir().join(format!("fan-sent-{}", random_hex(4).unwrap()));
        fs::create_dir_all(&root).unwrap();
        let file = root.join("总结.docx");
        fs::write(&file, "第一版").unwrap();
        let sent = keep(&root, &file).unwrap();
        fs::write(&file, "第二版，更长").unwrap();
        let held = sent["held"].as_str().unwrap();
        let got = read(&root, held, 0).unwrap();
        assert_eq!(STANDARD.decode(got["data"].as_str().unwrap()).unwrap(), "第一版".as_bytes());
        assert_eq!((sent["size"].as_u64(), &sent["name"], &sent["preview"]), (Some(9), &json!("总结.docx"), &Value::Null));
        assert!(read(&root, "../总结.docx", 0).is_err() && keep(&root, &root).is_err());

        // A picture gets a small one, a broken one is a file.
        let picture = root.join("图.png");
        DynamicImage::new_rgba8(2400, 1200).save(&picture).unwrap();
        let sent = keep(&root, &picture).unwrap();
        assert_eq!((sent["width"].as_u64(), sent["height"].as_u64()), (Some(2400), Some(1200)));
        let small = image::load_from_memory(&STANDARD.decode(sent["preview"].as_str().unwrap()).unwrap()).unwrap().into_rgb8();
        assert!(small.dimensions() == (1000, 500) && small.get_pixel(5, 5).0.iter().all(|c| *c > 250));
        fs::write(&picture, "no picture").unwrap();
        assert_eq!(keep(&root, &picture).unwrap()["mime"], "application/octet-stream");

        // Only what is old and in no message goes.
        let wanted = HashSet::from([held.to_owned()]);
        assert_eq!(tidy(&root, &wanted, Duration::from_secs(60)), 0);
        assert_eq!(tidy(&root, &wanted, Duration::ZERO), 2);
        assert!(read(&root, held, 0).is_ok());
        fs::remove_dir_all(root).unwrap();
    }
}
