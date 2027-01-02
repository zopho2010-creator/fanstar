//! People's computers: pairing, being online, which friends may have Bots there, and questions that want an answer at once.
pub mod pack;
mod store;

use std::{collections::BTreeMap, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use fan_protocol::{Awake, Harness, HostError, SILENCE_SECS, Update};
use serde_json::{Value, json};
use subtle::ConstantTimeEq;

use crate::platform::{
    App, Conn, Fail, MINUTE, Res, Tx,
    ids::{self, code_hash},
    not_found, now, sha256_hex,
};

pub use store::{Asked, Folder, Machine, Pairing, Share};

const ANSWER_WITHIN: Duration = Duration::from_secs(30);

pub fn offline() -> Fail {
    Fail::new(409, "machine_offline", "电脑离线")
}

// ---- pairing: the computer makes the secret itself and only ever tells its hash

pub async fn pair(app: &App, row: &Pairing) -> Res<String> {
    if row.credential_hash.len() != 64 {
        return Err(Fail::new(422, "invalid", "配对请求无效"));
    }
    let code = ids::short_code();
    store::add_pairing(&app.db, &code_hash(&code), row, now() + 10 * MINUTE).await?;
    Ok(code)
}

pub async fn pairing(app: &App, code: &str) -> Res<Pairing> {
    store::pairing(&app.db, &code_hash(code)).await?.ok_or_else(|| Fail::new(404, "bad_code", "配对码错误或已过期"))
}

/// Its id.
pub async fn approve(tx: &mut Tx, owner_id: &str, code: &str, name: &str) -> Res<String> {
    let row = store::take_pairing(tx, &code_hash(code)).await?.ok_or_else(|| Fail::new(404, "bad_code", "配对码错误或已过期"))?;
    tx.user(owner_id).await?;
    // One computer is never there twice.
    if let Some(id) = store::same(&mut **tx, owner_id, &row).await?
        && store::replace(tx, owner_id, &id, &row).await?
    {
        tx.tell("machine", &id);
        return Ok(id);
    }
    store::add(tx, owner_id, name, &row).await
}
/// Which of its owner's computers the one behind a code is, if it has been here before.
pub async fn same(app: &App, owner_id: &str, row: &Pairing) -> Res<Option<String>> {
    store::same(&app.db, owner_id, row).await
}
/// A computer that was set up anew takes the place of the one it was, with its Bots. What it signed in with before is worth nothing now.
pub async fn approve_as(tx: &mut Tx, owner_id: &str, code: &str, id: &str) -> Res<()> {
    let row = store::take_pairing(tx, &code_hash(code)).await?.ok_or_else(|| Fail::new(404, "bad_code", "配对码错误或已过期"))?;
    if !store::replace(tx, owner_id, id, &row).await? {
        return Err(Fail::new(409, "machine_online", "该电脑仍在线，请作为新电脑添加"));
    }
    tx.tell("machine", id);
    Ok(())
}

// ---- reading

/// `update_available`: this gateway hands out a newer program than the one that runs there.
pub async fn changed(app: &App, conn: &mut Conn, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    let mut rows = store::changed(&mut *conn, owner_id, since).await?;
    for row in &mut rows {
        let (build, files) = (row["build"].take(), serde_json::from_value(row["files"].take()).unwrap_or_default());
        let newer = pack::newer(app, row["platform"].as_str().unwrap_or_default(), build.as_str().unwrap_or_default(), &files).await;
        row["update_available"] = json!(newer.is_some());
        for own in ["build", "files"] {
            row.as_object_mut().map(|r| r.remove(own));
        }
    }
    Ok(rows)
}
pub async fn get(app: &App, id: &str) -> Res<Machine> {
    store::get(&app.db, id).await?.ok_or_else(not_found)
}
pub async fn get_in(tx: &mut Tx, id: &str) -> Res<Machine> {
    store::get(&mut **tx, id).await?.ok_or_else(not_found)
}
pub async fn many(conn: &mut Conn, ids: &[String]) -> Res<Vec<Machine>> {
    store::many(&mut *conn, ids).await
}
pub async fn mine(app: &App, owner_id: &str, id: &str) -> Res<Machine> {
    get(app, id).await.ok().filter(|m| m.owner_id == owner_id && !m.removed).ok_or_else(not_found)
}
pub async fn by_credential(app: &App, credential: &str) -> Res<Option<Machine>> {
    store::by_credential(&app.db, &sha256_hex(credential)).await
}
/// Whether this is what the tools of that conversation on this computer sign in with.
pub async fn is_tools_token(app: &App, id: &str, session_id: &str, token: &str) -> Res<bool> {
    let hash = store::credential_hash(&app.db, id).await?;
    Ok(hash.is_some_and(|hash| fan_protocol::tools_token(&hash, session_id).as_bytes().ct_eq(token.as_bytes()).into()))
}
pub async fn of_owner(tx: &mut Tx, owner_id: &str) -> Res<Vec<String>> {
    store::of_owner(tx, owner_id).await
}

// ---- changing (the owner's scope is locked by the caller where a transaction is passed)

pub async fn rename(app: &App, owner_id: &str, id: &str, name: &str) -> Res<()> {
    let machine = mine(app, owner_id, id).await?;
    let mut tx = with_friends(app, &machine).await?;
    store::rename(&mut tx, owner_id, id, name).await?;
    tell_friends(&mut tx, id).await?;
    tx.commit().await
}
/// Whether it takes newer programs by itself, and when it is kept from going to sleep. Its connection passes the latter on.
pub async fn set_up(app: &App, owner_id: &str, id: &str, auto_update: Option<bool>, awake: Option<Awake>) -> Res<()> {
    mine(app, owner_id, id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    store::set_up(&mut tx, owner_id, id, auto_update, awake).await?;
    tx.tell("machine", id);
    tx.commit().await
}
/// From now on its credential opens nothing. Its connection is told by whichever gateway holds it.
pub async fn remove(tx: &mut Tx, owner_id: &str, id: &str) -> Res<()> {
    store::remove(tx, owner_id, id).await?;
    tx.tell("machine", id);
    Ok(())
}
pub async fn used_directory(tx: &mut Tx, owner_id: &str, id: &str, path: &str) -> Res<()> {
    store::used_directory(tx, owner_id, id, path).await
}
pub async fn forget_directory(app: &App, owner_id: &str, id: &str, path: &str) -> Res<()> {
    mine(app, owner_id, id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    store::forget_directory(&mut tx, owner_id, id, path).await?;
    tx.commit().await
}

// ---- shared with friends. Bots of theirs work there with what its owner is signed in with.

/// What this person may do on this computer of somebody else.
pub async fn share(conn: &mut Conn, id: &str, user_id: &str) -> Res<Option<Share>> {
    store::share(&mut *conn, id, user_id).await
}
/// Both people are locked by the caller.
pub async fn set_share(tx: &mut Tx, share: &Share) -> Res<()> {
    store::set_share(tx, share).await
}
pub async fn revoke(tx: &mut Tx, share: &Share) -> Res<()> {
    store::revoke(tx, share).await
}
/// All a person has given or got, or only what is between two.
pub async fn shares_of(app: &App, user_id: &str, other: Option<&str>) -> Res<Vec<Share>> {
    store::shares_of(&app.db, user_id, other).await
}
pub async fn given(conn: &mut Conn, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    store::given(&mut *conn, owner_id, since).await
}
/// The computers of friends, with nothing about accounts, folders or programs that were not meant for them.
pub async fn got(conn: &mut Conn, user_id: &str, since: i64) -> Res<Vec<Value>> {
    let shown = |g: store::Got| {
        let (all, level) = (&g.harnesses.0, g.level.as_str());
        let may = |h: &&Harness| !h.hidden && all.contains(&h.id) && (h.ranges || level == "commands");
        let harnesses: Vec<Harness> = if g.revoked { vec![] } else { g.found.iter().filter(may).map(Harness::for_others).collect() };
        json!({"id": g.id, "owner_id": g.owner_id, "name": g.name, "platform": g.platform, "protocol": g.protocol,
            "online": g.online && !g.revoked, "harnesses": harnesses, "level": level, "show_quota": g.show_quota, "revoked": g.revoked})
    };
    Ok(store::got(&mut *conn, user_id, since).await?.into_iter().map(shown).collect())
}
/// A transaction that has locked the owner and everybody it is shared with, so that all of them can be told.
pub async fn with_friends(app: &App, machine: &Machine) -> Res<Tx> {
    loop {
        let friends = store::shared_with(&app.db, &machine.id).await?;
        let mut tx = Tx::begin(&app.db).await?;
        tx.users(friends.iter().chain([&machine.owner_id])).await?;
        // Sharing locks the owner as well: from here on nobody is added.
        if store::shared_with(&mut *tx, &machine.id).await? == friends {
            return Ok(tx);
        }
    }
}
/// Its friends read it again. They are locked, see `with_friends`.
pub async fn tell_friends(tx: &mut Tx, id: &str) -> Res<()> {
    for friend in store::shared_with(&mut **tx, id).await? {
        store::touch_share(tx, id, &friend).await?;
    }
    Ok(())
}

// ---- being online

pub struct Greeting<'a> {
    pub conn: &'a str,
    pub protocol: i64,
    pub version: &'a str,
    pub journal_id: &'a str,
    pub platform: &'a str,
    pub harnesses: &'a [Harness],
    pub build: &'a str,
    pub update: Option<&'a Update>,
    pub device: Option<&'a str>,
    pub files: &'a BTreeMap<String, String>,
    pub screen: bool,
}

/// When it was last heard: until it is `connected` again, that is since when it is away.
pub async fn last_seen(app: &App, id: &str) -> Res<Option<i64>> {
    store::last_seen(&app.db, id).await
}
pub async fn connected(tx: &mut Tx, machine: &Machine, hello: &Greeting<'_>) -> Res<()> {
    store::connected(tx, machine, hello, lease()).await
}
pub async fn set_harnesses(tx: &mut Tx, machine: &Machine, harnesses: &[Harness], update: Option<&Update>) -> Res<()> {
    store::set_harnesses(tx, machine, harnesses, update).await
}
fn lease() -> i64 {
    now() + SILENCE_SECS as i64 * 1000
}
/// False when a newer connection of the same computer has taken over, or it was removed.
pub async fn beat(app: &App, id: &str, conn: &str) -> Res<bool> {
    store::beat(&app.db, id, conn, lease()).await
}
/// This connection is over. False when another one has replaced it: then nothing changes.
pub async fn disconnected(tx: &mut Tx, machine: &Machine, conn: &str) -> Res<bool> {
    store::offline(tx, machine, Some(conn)).await
}
// ---- bringing them up to date

pub async fn all_online(app: &App) -> Res<Vec<Machine>> {
    store::all_online(&app.db).await
}
/// Whether this version is to be tried there now, without anybody asking for it. Then it counts as tried.
pub async fn try_version(app: &App, id: &str, version: &str) -> Res<bool> {
    store::try_version(&app.db, id, version).await
}
pub async fn tried_by_hand(app: &App, id: &str, version: &str) -> Res<()> {
    store::tried_by_hand(&app.db, id, version).await
}
/// The computer never heard of it.
pub async fn try_again_soon(app: &App, id: &str) -> Res<()> {
    store::try_again_soon(&app.db, id).await
}

/// How many are connected, of how many.
pub async fn online(app: &App) -> Res<(i64, i64)> {
    store::count_online(&app.db).await
}
pub async fn per_owner(app: &App) -> Res<Vec<(String, i64)>> {
    store::per_owner(&app.db).await
}
/// Computers whose gateway died with their connection.
pub async fn silent(app: &App) -> Res<Vec<Machine>> {
    store::silent(&app.db).await
}
pub async fn gone_silent(tx: &mut Tx, machine: &Machine) -> Res<bool> {
    store::offline(tx, machine, None).await
}

// ---- questions. The computer may be connected to another gateway, so they go through the database.

pub async fn ask(app: &App, machine: &Machine, op: &str, args: Value) -> Res<Value> {
    put(app, machine, op, args, None, ANSWER_WITHIN).await
}
/// A piece of a file a Bot sent, and how large all of it is.
pub async fn read_held(app: &App, id: &str, held: &str, from: u64) -> Res<(Vec<u8>, u64)> {
    let got = ask(app, &get(app, id).await?, "sent.read", json!({"held": held, "from": from})).await?;
    let data = STANDARD.decode(got["data"].as_str().unwrap_or_default()).map_err(Fail::broken)?;
    Ok((data, got["size"].as_u64().unwrap_or(0)))
}
/// All of it, piece by piece.
pub async fn read_all_held(app: &App, id: &str, held: &str, most: usize) -> Res<Vec<u8>> {
    let mut all = Vec::new();
    loop {
        let (piece, size) = read_held(app, id, held, all.len() as u64).await?;
        let last = piece.is_empty();
        all.extend(piece);
        if all.len() as u64 >= size || last || all.len() > most {
            return Ok(all);
        }
    }
}
/// For what takes a computer longer than a look into a folder.
pub async fn ask_patiently(app: &App, machine: &Machine, op: &str, args: Value) -> Res<Value> {
    put(app, machine, op, args, None, Duration::from_secs(75)).await
}
/// With something that is never written down in plain text: a named argument.
pub async fn ask_with_secret(app: &App, machine: &Machine, op: &str, args: Value, secret: (&str, &str)) -> Res<Value> {
    put(app, machine, op, args, Some(secret), ANSWER_WITHIN).await
}

const SEALED: &str = "_sealed";

async fn put(app: &App, machine: &Machine, op: &str, mut args: Value, secret: Option<(&str, &str)>, within: Duration) -> Res<Value> {
    if !machine.online {
        return Err(offline());
    }
    let id = ids::new_id("a");
    if let Some((name, text)) = secret {
        args[SEALED] = json!({"name": name, "text": STANDARD.encode(app.vault.seal(text, &id)?)});
    }
    let mut ear = app.hub.ear();
    ear.follow(format!("ask:{id}"));
    let mut tx = Tx::begin(&app.db).await?;
    store::add_ask(&mut tx, &id, &machine.id, op, &args).await?;
    tx.tell("machine", &machine.id);
    tx.commit().await?;
    let until = now() + within.as_millis() as i64;
    let answer = loop {
        if let Some(answer) = store::answer(&app.db, &id).await? {
            break Some(answer);
        }
        if now() > until {
            break None;
        }
        ear.wait(Duration::from_secs(3)).await;
    };
    store::drop_ask(&app.db, &id).await?;
    match answer {
        Some((_, Some(error))) => {
            let HostError { code, message, detail } = serde_json::from_value(error)?;
            Err(Fail { status: 409, code, message, detail })
        }
        Some((result, None)) => Ok(result.unwrap_or_default()),
        None => Err(Fail::new(504, "machine_silent", "电脑无响应，请稍后重试")),
    }
}

/// Questions nobody has passed on yet; each is given out once.
pub async fn take_asks(app: &App, machine_id: &str) -> Res<Vec<Asked>> {
    let mut asks = store::take_asks(&app.db, machine_id).await?;
    for (id, _, args, _) in &mut asks {
        if let Some(sealed) = args.as_object_mut().and_then(|a| a.remove(SEALED)) {
            let text = STANDARD.decode(sealed["text"].as_str().unwrap_or_default()).map_err(Fail::broken)?;
            args[sealed["name"].as_str().unwrap_or_default()] = json!(app.vault.read(&text, id)?);
        }
    }
    Ok(asks)
}
pub async fn answered(app: &App, machine_id: &str, id: &str, result: &Value, error: Option<&HostError>) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    store::set_answer(&mut tx, machine_id, id, result, error.map(serde_json::to_value).transpose()?).await?;
    tx.tell("ask", id);
    tx.commit().await
}

pub async fn tidy(app: &App) -> Res<()> {
    store::tidy(&app.db).await
}
