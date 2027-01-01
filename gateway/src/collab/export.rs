//! Everything a person can see here, packed for them to take along. It is read the way their page reads it, so nothing gets in that
//! they could not see anyway.
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs::File,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};
use zip::{ZipWriter, write::SimpleFileOptions};

use super::{answer, news};
use crate::{
    chat,
    identity::{self, Export},
    panel,
    platform::{App, Fail, Res, Tx, not_found, push::Push},
    runs,
};

const PAGE: &str = include_str!("../../pages/export.html");
const ABOUT: [&str; 9] = [
    "这是你在繁星里的数据。",
    "",
    "资料.json：账户、通讯录、电脑和 Bot",
    "聊天：每个聊天一个文件夹，用浏览器打开里面的“聊天记录.html”",
    "　　附件：聊天里的图片和文件",
    "　　侧栏：待办、相册等插件里的内容",
    "我的插件：收进插件库的插件",
    "",
    "不含密码、密钥和他人的私密资料。Bot 修改的文件保存在其所在的电脑上。",
];

pub async fn state(app: &App, user_id: &str) -> Res<Value> {
    let found = identity::export_of(app, user_id).await?;
    Ok(found.map_or(
        json!({"state": "none"}),
        |e| json!({"state": e.state, "size": e.size, "created_at": e.created_at, "expires_at": e.expires_at}),
    ))
}
pub async fn ask(app: &App, user_id: &str) -> Res<()> {
    drop_files(app, &identity::ask_export(app, user_id).await?).await;
    Ok(())
}
/// Their own, when it is ready.
pub async fn file(app: &App, user_id: &str) -> Res<PathBuf> {
    let found = identity::export_of(app, user_id).await?.filter(|e| e.state == "ready").ok_or_else(not_found)?;
    Ok(app.files.export(&found.id))
}
/// All of a user, or what has expired.
pub async fn forget(app: &App, user_id: Option<&str>) -> Res<()> {
    drop_files(app, &identity::drop_exports(app, user_id).await?).await;
    Ok(())
}
async fn drop_files(app: &App, ids: &[String]) {
    for id in ids {
        let _ = tokio::fs::remove_file(app.files.export(id)).await;
    }
}

/// Pack what was asked for, one after the other. Returns when there is nothing left.
pub async fn work(app: &App) -> Res<()> {
    while let Some(export) = identity::next_export(app).await? {
        let done = match pack(app, &export, &app.files.export(&export.id)).await {
            Ok(size) => finish(app, &export, size).await?,
            Err(fail) => {
                tracing::warn!("export {}: {} {:?}", export.id, fail.message, fail.detail);
                false
            }
        };
        if !done {
            drop_files(app, &[export.id]).await;
        }
    }
    Ok(())
}
async fn finish(app: &App, export: &Export, size: i64) -> Res<bool> {
    let mut tx = Tx::begin(&app.db).await?;
    if !identity::end_export(&mut tx, &export.id, size).await? {
        return Ok(false);
    }
    let note =
        Push {
            kind: "social", title: "数据导出已完成，可以下载", text: "3 天内有效", open: "/me/export".into(), tag: "export".into()
        };
    identity::tell(&mut tx, &export.user_id, &note).await?;
    tx.commit().await?;
    Ok(true)
}

/// Writing waits for the disk, so it steps aside for the others on this thread.
struct Pack(ZipWriter<BufWriter<File>>);
impl Pack {
    fn begin(&mut self, name: &str, squeeze: bool) -> Res<()> {
        let method = if squeeze { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored };
        self.0.start_file(name, SimpleFileOptions::default().compression_method(method).large_file(true)).map_err(Fail::broken)
    }
    fn write(&mut self, text: &str) -> Res<()> {
        tokio::task::block_in_place(|| self.0.write_all(text.as_bytes())).map_err(Fail::broken)
    }
    fn add(&mut self, name: &str, text: &str) -> Res<()> {
        self.begin(name, true)?;
        self.write(text)
    }
    /// Left out when the contents are not there any more.
    fn copy(&mut self, name: &str, from: &Path) -> Res<()> {
        let Ok(mut file) = File::open(from) else { return Ok(()) };
        self.begin(name, false)?;
        tokio::task::block_in_place(|| io::copy(&mut file, &mut self.0)).map(drop).map_err(Fail::broken)
    }
    fn end(self) -> Res<i64> {
        tokio::task::block_in_place(|| {
            let file = self.0.finish().map_err(Fail::broken)?.into_inner().map_err(Fail::broken)?;
            file.sync_all().map_err(Fail::broken)?;
            Ok(file.metadata().map_err(Fail::broken)?.len() as i64)
        })
    }
}

/// A name a folder or file can have on every computer; the end of a long one is kept, it says what kind of file it is.
fn safe(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    let name: Vec<char> = name.trim_matches([' ', '.']).chars().collect();
    match name.len() {
        0 => "未命名".into(),
        1..=80 => name.into_iter().collect(),
        n => name[..59].iter().chain(['…'].iter()).chain(&name[n - 20..]).collect(),
    }
}
/// Data inside a page: no text can end the block it stands in.
fn block(class: &str, value: &Value) -> String {
    format!("<script class=\"{class}\" type=\"application/json\">{}</script>\n", value.to_string().replace('<', "\\u003c"))
}
fn pretty(value: &impl serde::Serialize) -> Res<String> {
    Ok(serde_json::to_string_pretty(value)?)
}

async fn pack(app: &App, export: &Export, path: &Path) -> Res<i64> {
    let me = export.user_id.as_str();
    let mut out = Pack(ZipWriter::new(BufWriter::new(File::create(path).map_err(Fail::broken)?)));
    out.add("说明.txt", &ABOUT.join("\r\n"))?;
    let own = news::of_user(app, me, 0).await?;
    if let Some(key) = own["me"]["avatar"].as_str() {
        out.copy("头像.webp", &app.files.path(key))?;
    }
    out.add("资料.json", &pretty(&own)?)?;
    for (i, row) in panel::library(app, me, &[]).await?.into_iter().enumerate() {
        let (manifest, html) = panel::code(app, row["hash"].as_str().unwrap_or_default()).await?;
        let name = format!("我的插件/{:02} {}", i + 1, safe(&manifest.name));
        out.add(&format!("{name}.json"), &pretty(&manifest)?)?;
        out.add(&format!("{name}.html"), &html)?;
    }
    for (i, id) in chat::newest_first(app, &chat::of_user(app, me).await?).await?.iter().enumerate() {
        if !identity::hold_export(app, &export.id).await? {
            return Err(Fail::new(409, "not_wanted", "不再需要"));
        }
        add_chat(app, &mut out, me, id, i + 1).await?;
    }
    out.end()
}

async fn add_chat(app: &App, out: &mut Pack, me: &str, id: &str, number: usize) -> Res<()> {
    let Some((names, title)) = names(app, me, id).await? else { return Ok(()) };
    let folder = format!("聊天/{number:03} {}", safe(&title));
    let (mut wanted, mut before) = (BTreeSet::new(), i64::MAX);
    out.begin(&format!("{folder}/聊天记录.html"), true)?;
    out.write(PAGE)?;
    loop {
        let mut page = match news::older(app, id, me, before, None).await {
            Ok(page) => page,
            Err(fail) if fail.status == 404 => break, // they left it, or it was dissolved, while this was being packed
            Err(fail) => return Err(fail),
        };
        let (runs, mut parts, more) = (page["runs"].take(), page["parts"].take(), page["more"] == true);
        complete(app, &mut parts).await?;
        let mut rows = page["messages"].take();
        for row in rows.as_array_mut().into_iter().flatten() {
            let steps = steps(row["id"].as_str().unwrap_or_default(), &runs, &parts);
            if !steps.is_empty() {
                row["steps"] = steps.into();
            }
            for part in chat::leaves_mut(&mut row["parts"]).into_iter().filter(|p| p["kind"] == "file") {
                if let Some(found) = attachment(app, me, part["id"].as_str().unwrap_or_default()).await? {
                    part["path"] = json!(found.0);
                    wanted.insert(found);
                }
            }
        }
        out.write(&block("messages", &rows))?;
        if !more || rows.as_array().is_none_or(Vec::is_empty) {
            break;
        }
        before = rows[0]["seq"].as_i64().unwrap_or(0);
    }
    out.write(&block("chat", &json!({"title": title, "names": names})))?;
    for (name, items) in contents(app, id).await? {
        let mut ids = HashSet::new();
        mentioned(&items, &mut ids);
        for file in ids {
            wanted.extend(attachment(app, me, &file).await?);
        }
        out.add(&format!("{folder}/侧栏/{}.json", safe(&name)), &pretty(&items)?)?;
    }
    for (name, blob) in wanted {
        out.copy(&format!("{folder}/{name}"), &app.files.path(&blob))?;
    }
    Ok(())
}

/// Who is or was here, and what the chat is called for this person. None when they are not in it any more.
async fn names(app: &App, me: &str, id: &str) -> Res<Option<(Map<String, Value>, String)>> {
    let Some(seen) = news::of_chat(app, id, me, 0, 1).await? else { return Ok(None) };
    let mut names = Map::new();
    for (list, name) in [("people", "name"), ("bots", "name"), ("members", "nickname")] {
        for row in seen[list].as_array().into_iter().flatten().filter(|r| r[name].is_string()) {
            names.insert(row["id"].as_str().unwrap_or_default().to_owned(), row[name].clone());
        }
    }
    let other = names.iter().find(|(who, _)| *who != me).and_then(|(_, name)| name.as_str());
    let title = match (seen["title"].as_str(), other) {
        (Some(title), Some(bot)) if seen["parent_id"].is_string() => format!("{bot} {title}"),
        (title, other) => title.or(other).unwrap_or_default().to_owned(),
    };
    Ok(Some((names, title)))
}

/// A page gets steps without what came out of them and what they changed; here it is all of it.
async fn complete(app: &App, parts: &mut Value) -> Res<()> {
    for part in parts.as_array_mut().into_iter().flatten().filter(|p| p["body"]["more"] == true) {
        match runs::part(app, part["run_id"].as_str().unwrap_or_default(), part["pos"].as_i64().unwrap_or(0)).await {
            Ok(body) => part["body"] = body,
            Err(fail) if fail.status == 404 => {}
            Err(fail) => return Err(fail),
        }
    }
    Ok(())
}
/// What a Bot did for this answer.
fn steps(message_id: &str, runs: &Value, parts: &Value) -> Vec<Value> {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let from = |reply: &Value| reply["from_pos"].as_i64().unwrap_or(0);
    let Some((run, start)) = list(runs).into_iter().find_map(|r| {
        let start = list(&r["replies"]).iter().find(|p| p["message_id"] == message_id).map(from)?;
        Some((r, start))
    }) else {
        return vec![];
    };
    let end = list(&run["replies"]).iter().map(from).filter(|pos| *pos > start).min().unwrap_or(i64::MAX);
    let pos = |p: &Value| p["pos"].as_i64().unwrap_or(0);
    let here: Vec<&Value> =
        parts.as_array().into_iter().flatten().filter(|p| p["run_id"] == run["id"] && (start..end).contains(&pos(p))).collect();
    let remarks: HashMap<i64, String> = answer::told(here.iter().map(|p| (pos(p), &p["body"]))).remarks.into_iter().collect();
    let shown = |p: &&Value| match (p["body"]["kind"] == "text", remarks.get(&pos(p))) {
        (true, remark) => remark.map(|text| json!({"kind": "text", "text": text})),
        _ => Some(p["body"].clone()),
    };
    here.iter().filter_map(shown).collect()
}

/// Where a file goes, and its contents. None when this person may not see it.
async fn attachment(app: &App, me: &str, id: &str) -> Res<Option<(String, String)>> {
    match chat::readable_file(app, me, id).await {
        // The file itself is on the computer of the Bot; of a picture there is a small one here.
        Ok(file) if file.held.is_some() && file.blob.is_empty() => Ok(None),
        Ok(file) if file.held.is_some() => {
            Ok(Some((format!("附件/{}-{}-预览.jpg", &file.id[file.id.len().saturating_sub(6)..], safe(&file.name)), file.blob)))
        }
        Ok(file) => Ok(Some((format!("附件/{}-{}", &file.id[file.id.len().saturating_sub(6)..], safe(&file.name)), file.blob))),
        Err(fail) if fail.status == 404 => Ok(None),
        Err(fail) => Err(fail),
    }
}
/// The files somewhere in the contents of a component.
fn mentioned(value: &Value, out: &mut HashSet<String>) {
    match value {
        Value::String(text) if text.starts_with("f_") => {
            out.insert(text.clone());
        }
        Value::Array(items) => items.iter().for_each(|v| mentioned(v, out)),
        Value::Object(fields) => fields.values().for_each(|v| mentioned(v, out)),
        _ => {}
    }
}
async fn contents(app: &App, chat_id: &str) -> Res<Vec<(String, Value)>> {
    let conn = &mut *app.db.acquire().await?;
    let mut out = Vec::new();
    for (i, placed) in panel::placed_in(conn, chat_id).await?.into_iter().enumerate() {
        let items = panel::items(conn, &placed.id, 0).await?;
        if !items.is_empty() {
            out.push((format!("{:02} {}", i + 1, placed.manifest.name), items.into()));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fit_every_computer_and_text_stays_in_its_block() {
        assert_eq!(safe("a/b:c?"), "a_b_c_");
        assert_eq!(safe(".. "), "未命名");
        let long = safe(&format!("{}.png", "长".repeat(200)));
        assert!(long.chars().count() == 80 && long.ends_with(".png"));
        assert_eq!(block("messages", &json!("</script><script>alert(1)")).matches("</script").count(), 1);
    }
}
