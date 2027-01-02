use fan_protocol::Command;
use serde::Serialize;
use serde_json::Value;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor, types::Json};

use crate::platform::{Conn, Db, Res, Tx, new_id, now, q, qa, qs};

#[derive(Debug, Clone, FromRow)]
pub struct Bot {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub shape: i32,
    pub color: i32,
    /// The first sentence of `persona`, for its card. `collab::team` writes it.
    pub duty: String,
    /// Where it works: a program on a computer, which may use a model API, or only such an API.
    pub machine_id: Option<String>,
    pub harness: Option<String>,
    pub api_id: Option<String>,
    pub directory: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// With so much in its context it is made shorter; 0 or none is as full as can be.
    pub context_limit: Option<i64>,
    /// The same in percent, as older pages choose it.
    pub compact_at: Option<i16>,
    pub permission: String,
    pub joinable: bool,
    /// Of the library; none is the pack that comes with fan.
    pub pack_id: Option<String>,
    /// Which account of the Harness; none: the login of the computer itself.
    pub account: Option<String>,
    /// Who it is and how it talks, as its owner wrote it. Nobody else reads it.
    pub persona: String,
    /// Its computer is somebody else's.
    pub lent: bool,
    /// Friends of its owner may talk to it for a while.
    pub archived: bool,
    pub deleted: bool,
}

/// What the owner fills in.
#[derive(Debug, Clone)]
pub struct Draft {
    pub name: String,
    pub shape: i32,
    pub color: i32,
    pub duty: String,
    pub machine_id: Option<String>,
    pub harness: Option<String>,
    pub api_id: Option<String>,
    pub directory: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub context_limit: Option<i64>,
    pub compact_at: Option<i16>,
    pub permission: String,
    pub joinable: bool,
    pub pack_id: Option<String>,
    pub account: Option<String>,
    pub persona: String,
    pub lent: bool,
}

impl From<Bot> for Draft {
    fn from(b: Bot) -> Self {
        let Bot {
            name,
            shape,
            color,
            duty,
            machine_id,
            harness,
            api_id,
            directory,
            model,
            effort,
            context_limit,
            compact_at,
            permission,
            joinable,
            pack_id,
            account,
            persona,
            lent,
            ..
        } = b;
        Self {
            name,
            shape,
            color,
            duty,
            machine_id,
            harness,
            api_id,
            directory,
            model,
            effort,
            context_limit,
            compact_at,
            permission,
            joinable,
            pack_id,
            account,
            persona,
            lent,
        }
    }
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Profile {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub shape: i32,
    pub color: i32,
    pub duty: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub context_limit: Option<i64>,
    pub permission: String,
    pub archived: bool,
    #[serde(skip)]
    pub machine_id: Option<String>,
    #[serde(skip)]
    pub harness: Option<String>,
    #[serde(skip)]
    pub api_id: Option<String>,
    #[serde(skip)]
    pub pack_id: Option<String>,
}

const BOT: &str = "SELECT id, owner_id, name, shape, color, duty, machine_id, harness, api_id, directory, model, effort, context_limit, compact_at, permission, joinable, pack_id, account, persona, lent, \
                   archived_at IS NOT NULL AS archived, deleted FROM bots WHERE id = $1";

pub async fn get(db: impl PgExecutor<'_>, id: &str) -> Res<Option<Bot>> {
    Ok(qa!(BOT, id).fetch_optional(db).await?)
}
pub async fn changed(db: impl PgExecutor<'_>, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT to_jsonb(b) - 'rev' - 'archived_at' - 'work' - 'commands' || jsonb_build_object('archived', archived_at IS NOT NULL) FROM bots b WHERE owner_id = $1 AND rev > $2 ORDER BY created_at";
    Ok(qs!(sql, owner_id, since).fetch_all(db).await?)
}
pub async fn profiles(db: impl PgExecutor<'_>, ids: &[String]) -> Res<Vec<Profile>> {
    let sql = "SELECT id, owner_id, name, shape, color, '' AS duty, model, effort, context_limit, permission, archived_at IS NOT NULL AS archived, machine_id, harness, api_id, pack_id FROM bots WHERE id = ANY($1)";
    Ok(qa!(sql, ids).fetch_all(db).await?)
}
pub async fn on_machine(db: &Db, machine_id: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT id FROM bots WHERE machine_id = $1 AND archived_at IS NULL", machine_id).fetch_all(db).await?)
}
pub async fn on_api(db: &Db, api_id: &str, owner_id: Option<&str>) -> Res<Vec<String>> {
    let sql = "SELECT id FROM bots WHERE api_id = $1 AND archived_at IS NULL AND ($2::text IS NULL OR owner_id = $2)";
    Ok(qs!(sql, api_id, owner_id).fetch_all(db).await?)
}
/// The model for work of a program outside a chat: that of this Bot if it runs there, else one its owner chose for another. The
/// program's own default is not always one the account may use.
pub async fn model_there(conn: &mut Conn, owner_id: &str, machine_id: &str, harness: &str, bot_id: &str) -> Res<Option<String>> {
    let sql = "SELECT model FROM bots WHERE owner_id = $1 AND machine_id = $2 AND harness = $3 AND api_id IS NULL AND archived_at IS NULL AND NOT deleted ORDER BY id = $4 DESC, model IS NULL, id DESC LIMIT 1";
    let model: Option<Option<String>> = qs!(sql, owner_id, machine_id, harness, bot_id).fetch_optional(conn).await?;
    Ok(model.flatten())
}
/// The ones this person has on somebody else's computer.
pub async fn lent_on(tx: &mut Tx, machine_id: &str, owner_id: &str) -> Res<Vec<String>> {
    let sql = "SELECT id FROM bots WHERE machine_id = $1 AND owner_id = $2 AND NOT deleted ORDER BY id";
    Ok(qs!(sql, machine_id, owner_id).fetch_all(&mut **tx).await?)
}
pub async fn of_owner(db: impl PgExecutor<'_>, owner_id: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT id FROM bots WHERE owner_id = $1 AND archived_at IS NULL", owner_id).fetch_all(db).await?)
}

pub async fn set_pack(tx: &mut Tx, id: &str, pack_id: &str, rev: i64) -> Res<()> {
    q!("UPDATE bots SET pack_id = $2, rev = $3 WHERE id = $1", id, pack_id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn with_pack(tx: &mut Tx, owner_id: &str, pack_id: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT id FROM bots WHERE owner_id = $1 AND pack_id = $2 AND archived_at IS NULL", owner_id, pack_id)
        .fetch_all(&mut **tx)
        .await?)
}
/// All Bots with this account, archived ones as well.
pub async fn with_account(db: &Db, machine_id: &str, harness: &str, account: &str) -> Res<Vec<String>> {
    Ok(qs!(
        "SELECT id FROM bots WHERE machine_id = $1 AND harness = $2 AND account = $3 AND NOT deleted ORDER BY id",
        machine_id,
        harness,
        account
    )
    .fetch_all(db)
    .await?)
}
pub async fn move_account(tx: &mut Tx, owner_id: &str, machine_id: &str, harness: &str, from: &str, to: Option<&str>) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    let sql = "UPDATE bots SET account = $5, rev = $6 WHERE owner_id = $1 AND machine_id = $2 AND harness = $3 AND account = $4";
    q!(sql, owner_id, machine_id, harness, from, to, rev).execute(&mut **tx).await?;
    Ok(())
}

pub async fn move_api(tx: &mut Tx, owner_id: &str, from: &str, to: &str) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    q!("UPDATE bots SET api_id = $3, rev = $4 WHERE owner_id = $1 AND api_id = $2", owner_id, from, to, rev).execute(&mut **tx).await?;
    Ok(())
}

/// `None` when the name is taken. The owner is locked, so two of the same name cannot appear at once.
pub async fn save(tx: &mut Tx, owner_id: &str, id: Option<&str>, d: &Draft) -> Res<Option<String>> {
    let rev = tx.user(owner_id).await?;
    let taken = "SELECT EXISTS (SELECT 1 FROM bots WHERE owner_id = $1 AND lower(name) = lower($2) AND archived_at IS NULL AND id IS DISTINCT FROM $3)";
    if qs!(taken, owner_id, &d.name, id).fetch_one(&mut **tx).await? {
        return Ok(None);
    }
    let sql = if id.is_some() {
        "UPDATE bots SET name = $4, shape = $5, color = $6, duty = $7, machine_id = $8, harness = $9, directory = $10, model = $11, effort = $12, permission = $13, \
         joinable = $14, rev = $15, pack_id = $16, api_id = $17, account = $18, persona = $19, lent = $20, compact_at = $21, context_limit = $22, \
         commands = CASE WHEN machine_id IS DISTINCT FROM $8 OR harness IS DISTINCT FROM $9 THEN NULL ELSE commands END WHERE id = $1 AND owner_id = $2 AND $3 > 0"
    } else {
        "INSERT INTO bots (id, owner_id, created_at, name, shape, color, duty, machine_id, harness, directory, model, effort, permission, joinable, rev, pack_id, api_id, account, persona, lent, compact_at, context_limit) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22)"
    };
    let id = id.map_or_else(|| new_id("b"), str::to_owned);
    let query =
        q!(AssertSqlSafe(sql), &id, owner_id, now(), &d.name, d.shape, d.color, &d.duty, &d.machine_id, &d.harness, &d.directory, &d.model);
    query
        .bind(&d.effort)
        .bind(&d.permission)
        .bind(d.joinable)
        .bind(rev)
        .bind(&d.pack_id)
        .bind(&d.api_id)
        .bind(&d.account)
        .bind(&d.persona)
        .bind(d.lent)
        .bind(d.compact_at)
        .bind(d.context_limit)
        .execute(&mut **tx)
        .await?;
    Ok(Some(id))
}
/// What can be typed with a `/` where it works; none as long as that is not known.
pub async fn commands(tx: &mut Tx, id: &str) -> Res<Option<Vec<Command>>> {
    let found: Option<Json<Vec<Command>>> = qs!("SELECT commands FROM bots WHERE id = $1", id).fetch_one(&mut **tx).await?;
    Ok(found.map(|c| c.0))
}
pub async fn set_commands(tx: &mut Tx, id: &str, commands: &[Command]) -> Res<()> {
    q!("UPDATE bots SET commands = $2 WHERE id = $1 AND commands IS DISTINCT FROM $2", id, Json(commands)).execute(&mut **tx).await?;
    Ok(())
}
pub async fn archive(tx: &mut Tx, bot: &Bot, archived: bool, deleted: bool) -> Res<bool> {
    let rev = tx.user(&bot.owner_id).await?;
    let sql = "UPDATE bots SET archived_at = $2, deleted = $3, rev = $4 WHERE id = $1 AND ($2 IS NOT NULL OR NOT EXISTS \
               (SELECT 1 FROM bots o WHERE o.owner_id = bots.owner_id AND lower(o.name) = lower(bots.name) AND o.archived_at IS NULL AND o.id <> bots.id))";
    Ok(q!(sql, &bot.id, archived.then(now), deleted, rev).execute(&mut **tx).await?.rows_affected() > 0)
}

#[cfg(test)]
impl Bot {
    pub fn example() -> Self {
        let text = String::new;
        Self {
            id: "b_1".into(),
            owner_id: text(),
            name: "甲".into(),
            shape: 0,
            color: 0,
            duty: text(),
            machine_id: Some(text()),
            harness: Some(text()),
            api_id: None,
            directory: None,
            model: None,
            effort: None,
            context_limit: None,
            compact_at: None,
            permission: "ask".into(),
            joinable: false,
            pack_id: None,
            account: None,
            persona: text(),
            lent: false,
            archived: false,
            deleted: false,
        }
    }
}

/// How many each user has.
pub async fn per_owner(db: &Db) -> Res<Vec<(String, i64)>> {
    Ok(qa!("SELECT owner_id, count(*) FROM bots WHERE archived_at IS NULL AND NOT deleted GROUP BY owner_id").fetch_all(db).await?)
}
