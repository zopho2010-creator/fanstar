//! Where uploaded bytes live. Business modules only know a key; an object store can replace this file.
use std::path::{Path, PathBuf};

use axum::body::Bytes;
use futures_util::{Stream, StreamExt};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::{Fail, Res, ids, new_id};

#[derive(Clone)]
pub struct Files {
    root: PathBuf,
    exports: PathBuf,
}
pub struct Saved {
    pub key: String,
    pub size: i64,
    pub sha256: String,
}

impl Files {
    pub fn open(root: &Path) -> std::io::Result<Self> {
        let (root, exports) = (root.join("files"), root.join("exports"));
        std::fs::create_dir_all(&root)?;
        std::fs::create_dir_all(&exports)?;
        Ok(Self { root, exports })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn path(&self, key: &str) -> PathBuf {
        let prefix = key
            .len()
            .checked_sub(2)
            .and_then(|start| key.get(start..))
            .filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or("__");
        self.root.join(prefix).join(key)
    }

    /// Where what a person takes along is packed.
    pub fn export(&self, id: &str) -> PathBuf {
        self.exports.join(id).with_extension("zip")
    }

    /// Store a stream. Nothing is left behind when it is too large or breaks off.
    pub async fn save<E>(&self, mut chunks: impl Stream<Item = Result<Bytes, E>> + Unpin, limit: u64) -> Res<Saved> {
        let key = new_id("b");
        let path = self.path(&key);
        tokio::fs::create_dir_all(path.parent().expect("a file is in a folder")).await?;
        let part = path.with_extension("part");
        let written = async {
            let (mut out, mut size, mut digest) = (tokio::fs::File::create(&part).await?, 0u64, Sha256::new());
            while let Some(chunk) = chunks.next().await {
                let chunk = chunk.map_err(|_| Fail::new(400, "upload_broken", "上传中断，请重试"))?;
                size += chunk.len() as u64;
                if size > limit {
                    return Err(Fail::new(413, "file_too_large", format!("文件不能超过 {} MB", limit >> 20)));
                }
                digest.update(&chunk);
                out.write_all(&chunk).await?;
            }
            if size == 0 {
                return Err(Fail::new(400, "file_empty", "文件为空"));
            }
            out.flush().await?;
            Ok((size, digest))
        }
        .await;
        match written {
            Ok((size, digest)) => {
                tokio::fs::rename(&part, &path).await?;
                Ok(Saved { key, size: size as i64, sha256: ids::hex(&digest.finalize()) })
            }
            Err(error) => {
                let _ = tokio::fs::remove_file(&part).await;
                Err(error)
            }
        }
    }

    pub async fn delete(&self, keys: &[String]) {
        for key in keys {
            // Being read right now on Windows: harmless, it is only a leftover.
            let _ = tokio::fs::remove_file(self.path(key)).await;
        }
    }
}
