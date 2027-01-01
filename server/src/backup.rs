//! Backups: the database of one moment with the key that opens the secrets in it, and beside them all files that were sent. A file
//! never changes, so each is copied once.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::Serialize;
use time::{Date, Duration, Month, OffsetDateTime, PrimitiveDateTime, Time};

use crate::{
    database::Database,
    place::{Place, Res, program, said, text, write_whole},
};

/// Older ones go, but never the last few.
const DAYS: i64 = 14;
const ALWAYS: usize = 3;
/// When in the night, by the clock of this computer.
const AT: (u8, u8) = (4, 30);

#[derive(Serialize, Debug, PartialEq)]
pub struct Kept {
    pub name: String,
    /// In milliseconds.
    pub at: i64,
    pub size: u64,
}

pub fn now() -> i64 {
    (OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}
fn name_of(at: OffsetDateTime) -> String {
    let (month, day) = (u8::from(at.month()), at.day());
    format!("fan-{:04}{month:02}{day:02}T{:02}{:02}{:02}Z", at.year(), at.hour(), at.minute(), at.second())
}
/// The names say when, as those of `deploy/backup-pg.sh` do.
fn time_of(name: &str) -> Option<i64> {
    let digits = name.strip_prefix("fan-")?.strip_suffix('Z')?;
    if digits.len() != 15 || !digits.is_ascii() || digits.as_bytes()[8] != b'T' {
        return None;
    }
    let part = |from: usize, to: usize| digits[from..to].parse::<u16>().ok();
    let small = |from: usize| part(from, from + 2).and_then(|n| u8::try_from(n).ok());
    let date = Date::from_calendar_date(i32::from(part(0, 4)?), Month::try_from(small(4)?).ok()?, small(6)?).ok()?;
    let time = Time::from_hms(small(9)?, small(11)?, small(13)?).ok()?;
    Some(PrimitiveDateTime::new(date, time).assume_utc().unix_timestamp() * 1000)
}

/// The newest first.
pub fn list(folder: &Path) -> Vec<Kept> {
    let mut all: Vec<Kept> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().strip_suffix(".dump")?.to_owned();
            Some(Kept { at: time_of(&name)?, size: entry.metadata().ok()?.len(), name })
        })
        .collect();
    all.sort_by_key(|k| -k.at);
    all
}

/// Whether the one of last night is missing: also when the computer was off then.
pub fn is_due(last: i64, now: OffsetDateTime) -> bool {
    let at = now.replace_time(Time::from_hms(AT.0, AT.1, 0).expect("a time of day"));
    let latest = if at > now { at - Duration::days(1) } else { at };
    last < latest.unix_timestamp() * 1000
}

/// Another disk where there is one, so that a broken one does not take both. Otherwise beside the data.
pub fn usual_folder(place: &Place) -> PathBuf {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW};
    const FIXED: u32 = 3;
    let system = std::env::var("SystemDrive").unwrap_or_default().to_uppercase();
    let other = ('C'..='Z').filter(|_| place.is_usual()).map(|letter| format!("{letter}:")).filter(|d| *d != system).find(|drive| {
        let root: Vec<u16> = format!("{drive}\\").encode_utf16().chain([0]).collect();
        let mut free = 0u64;
        // SAFETY: the text ends with a zero and outlives the calls; the number is ours.
        unsafe {
            GetDriveTypeW(root.as_ptr()) == FIXED
                && GetDiskFreeSpaceExW(root.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) != 0
                && free > 20 << 30
        }
    });
    other.map_or_else(|| place.root.join("backups"), |drive| PathBuf::from(format!("{drive}\\繁星备份")))
}

/// Everything everybody wrote is in there: a new folder is only for this user and the administrators of the computer.
async fn prepare(folder: &Path) -> Res<()> {
    if folder.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(folder).map_err(|e| format!("无法使用备份位置：{e}"))?;
    let me = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("System32/icacls.exe");
    let mut command = program(&system);
    command.arg(folder).args(["/inheritance:r", "/grant:r"]);
    command.args([format!("{me}:(OI)(CI)F"), "*S-1-5-32-544:(OI)(CI)F".into(), "*S-1-5-18:(OI)(CI)F".into()]);
    // Some disks know no such rights. There it stays as it is.
    let _ = said(command, std::time::Duration::from_secs(20)).await;
    Ok(())
}
/// Whether backups can go there.
pub async fn check(place: &Place, folder: &str) -> Res<PathBuf> {
    let path = PathBuf::from(folder.trim());
    if !path.is_absolute() {
        return Err(r"请输入完整的文件夹路径，例如 D:\繁星备份".into());
    }
    if [place.data(), place.cluster(), place.programs()].iter().any(|own| path.starts_with(own)) {
        return Err("不能放在服务器自己的文件夹里".into());
    }
    prepare(&path).await?;
    let probe = path.join(".fan-write");
    fs::write(&probe, "").map_err(|e| format!("无法写入该文件夹：{e}"))?;
    let _ = fs::remove_file(probe);
    Ok(path)
}

pub async fn make(place: &Place, database: &Database, folder: &Path) -> Res<String> {
    prepare(folder).await?;
    let mut at = OffsetDateTime::now_utc();
    while folder.join(name_of(at)).with_extension("dump").exists() {
        at += Duration::seconds(1);
    }
    let name = name_of(at);
    // The key first: a dump that is there can also be opened.
    if let Ok(key) = fs::read(place.data().join("secret.key")) {
        write_whole(&folder.join(&name).with_extension("key"), &key)?;
    }
    if let Err(why) = database.save(&folder.join(&name).with_extension("dump")).await {
        let _ = fs::remove_file(folder.join(&name).with_extension("key"));
        return Err(why);
    }
    let (from, to) = (place.data().join("files"), folder.join("files"));
    tokio::task::spawn_blocking(move || mirror(&from, &to)).await.map_err(text)??;
    for old in list(folder).into_iter().skip(ALWAYS).filter(|k| k.at < now() - DAYS * 86_400_000) {
        for kind in ["dump", "key"] {
            let _ = fs::remove_file(folder.join(&old.name).with_extension(kind));
        }
    }
    Ok(name)
}

fn walk(folder: &Path, below: &Path, out: &mut BTreeSet<PathBuf>) {
    for entry in fs::read_dir(folder.join(below)).into_iter().flatten().flatten() {
        let at = below.join(entry.file_name());
        if entry.path().is_dir() {
            walk(folder, &at, out);
        } else if at.extension().is_none_or(|e| e != "part") {
            out.insert(at);
        }
    }
}
fn all(folder: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    walk(folder, Path::new(""), &mut out);
    out
}
fn copy(from: &Path, to: &Path) -> Res<()> {
    fs::create_dir_all(to.parent().unwrap_or(to)).map_err(text)?;
    let part = to.with_extension("part");
    match fs::copy(from, &part) {
        // Deleted by its owner a moment ago.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !from.exists() => Ok(()),
        done => done.and_then(|_| fs::rename(&part, to)).map_err(text),
    }
}
/// What was deleted here is deleted there as well, once no backup that is kept can need it.
fn mirror(from: &Path, to: &Path) -> Res<()> {
    let (here, there) = (all(from), all(to));
    for file in &here {
        let size = |root: &Path| fs::metadata(root.join(file)).map(|m| m.len()).ok();
        if !there.contains(file) || size(from) != size(to) {
            copy(&from.join(file), &to.join(file))?;
        }
    }
    let list = to.with_extension("gone.json");
    let before: BTreeMap<PathBuf, u64> = fs::read(&list).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let today = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs() / 86_400;
    let mut gone = BTreeMap::new();
    for file in there.difference(&here) {
        let since = before.get(file).copied().unwrap_or(today);
        if today > since + DAYS as u64 {
            let _ = fs::remove_file(to.join(file));
        } else {
            gone.insert(file, since);
        }
    }
    if gone.is_empty() && before.is_empty() { Ok(()) } else { write_whole(&list, &serde_json::to_vec(&gone).map_err(text)?) }
}

/// Everything as it was then. The gateway must not run meanwhile.
pub async fn restore(place: &Place, database: &Database, folder: &Path, name: &str) -> Res<()> {
    if time_of(name).is_none() {
        return Err("没有这个备份".into());
    }
    let dump = folder.join(name).with_extension("dump");
    if !dump.is_file() {
        return Err("没有这个备份".into());
    }
    let (from, to) = (folder.join("files"), place.data().join("files"));
    let files = move || all(&from).difference(&all(&to)).try_for_each(|file| copy(&from.join(file), &to.join(file)));
    tokio::task::spawn_blocking(files).await.map_err(text)??;
    database.load(&dump).await?;
    if let Ok(key) = fs::read(folder.join(name).with_extension("key")) {
        fs::create_dir_all(place.data()).map_err(text)?;
        write_whole(&place.data().join("secret.key"), &key)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::tests::Temp;

    #[test]
    fn the_name_says_when() {
        let at = OffsetDateTime::from_unix_timestamp(1_798_720_496).unwrap();
        assert_eq!(time_of(&name_of(at)), Some(1_798_720_496_000));
        for wrong in ["fan-20261331T000000Z", "fan-x", "../fan-20261231T000000Z", "fan-20261231T000000Z.dump", "fan-é0261231T00000Z"] {
            assert_eq!(time_of(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn one_is_made_every_night_or_as_soon_as_the_computer_is_on() {
        let at = |day: i64, hour: i64, minute: i64| OffsetDateTime::from_unix_timestamp(day * 86_400 + hour * 3600 + minute * 60).unwrap();
        let last = |t: OffsetDateTime| t.unix_timestamp() * 1000;
        assert!(is_due(0, at(100, 1, 0)));
        assert!(!is_due(last(at(99, 4, 31)), at(100, 4, 29)));
        assert!(is_due(last(at(99, 4, 31)), at(100, 4, 30)));
        assert!(is_due(last(at(97, 4, 31)), at(100, 2, 0)));
        assert!(!is_due(last(at(100, 4, 30)), at(100, 23, 0)));
    }

    #[test]
    fn files_are_copied_once_and_stay_a_while_after_they_were_deleted() {
        let temp = Temp::new();
        let (from, to) = (temp.0.join("files"), temp.0.join("b/files"));
        fs::create_dir_all(from.join("ab")).unwrap();
        fs::write(from.join("ab/one"), "1").unwrap();
        fs::write(from.join("ab/two.part"), "2").unwrap();
        mirror(&from, &to).unwrap();
        assert_eq!(all(&to).into_iter().collect::<Vec<_>>(), [PathBuf::from("ab").join("one")]);
        fs::remove_file(from.join("ab/one")).unwrap();
        mirror(&from, &to).unwrap();
        assert!(to.join("ab/one").exists());
        fs::write(to.with_extension("gone.json"), r#"{"ab\\one": 5}"#).unwrap();
        mirror(&from, &to).unwrap();
        assert!(!to.join("ab/one").exists());
    }
}
