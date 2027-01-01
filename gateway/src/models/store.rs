use serde_json::{Value, json};
use sqlx::{FromRow, PgExecutor, types::Json};

use super::{Balance, BalanceFrom, Model, Protocol, Usage};
use crate::platform::{Db, Res, Tx, now, q, qa, qs};

#[derive(Clone, FromRow)]
pub struct Api {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    #[sqlx(try_from = "String")]
    pub protocol: Protocol,
    pub base_url: String,
    pub(super) key: Vec<u8>,
    pub keyed_at: i64,
    pub models: Json<Vec<Model>>,
    pub chosen: Option<Json<Vec<String>>>,
    pub enabled: bool,
    pub problem: Option<String>,
    pub balance_from: Option<Json<BalanceFrom>>,
    pub balance: Option<Json<Balance>>,
    pub deleted: bool,
}

const API: &str = "SELECT id, owner_id, name, protocol, base_url, key, keyed_at, models, chosen, enabled, problem, balance_from, balance, \
                   deleted_at IS NOT NULL AS deleted FROM apis WHERE id = $1";

pub async fn get(db: impl PgExecutor<'_>, id: &str) -> Res<Option<Api>> {
    Ok(qa!(API, id).fetch_optional(db).await?)
}

/// What an owner sees of their own: never the key. One of somebody else that they could use once is gone.
pub async fn news(db: &mut sqlx::PgConnection, user_id: &str, since: i64) -> Res<Vec<Value>> {
    let own = "SELECT jsonb_strip_nulls(jsonb_build_object('id', id, 'mine', true, 'name', name, 'protocol', protocol, 'base_url', base_url, 'enabled', enabled, \
               'problem', problem, 'detail', detail, 'balance', balance, 'balance_from', balance_from, 'created_at', created_at, 'removed', deleted_at IS NOT NULL)) \
               || jsonb_build_object('models', models, 'chosen', chosen) FROM apis WHERE owner_id = $1 AND rev > $2 ORDER BY created_at";
    let once = "SELECT jsonb_build_object('id', a.id, 'mine', false, 'name', a.name, 'protocol', a.protocol, 'enabled', false, 'created_at', g.created_at, \
                'removed', true, 'chosen', NULL, 'models', '[]'::jsonb) FROM api_grants g JOIN apis a ON a.id = g.api_id WHERE g.user_id = $1 AND g.rev > $2 ORDER BY g.created_at";
    let mut rows: Vec<Value> = qs!(own, user_id, since).fetch_all(&mut *db).await?;
    rows.extend(qs!(once, user_id, since).fetch_all(&mut *db).await?);
    Ok(rows)
}

/// Its owner reads everything about it again.
async fn seen_anew(tx: &mut Tx, api: &Api) -> Res<()> {
    let rev = tx.user(&api.owner_id).await?;
    q!("UPDATE apis SET rev = $2 WHERE id = $1", &api.id, rev).execute(&mut **tx).await?;
    Ok(())
}

/// The one that was added with this request before.
pub async fn added(db: impl PgExecutor<'_>, owner_id: &str, client_id: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT id FROM apis WHERE owner_id = $1 AND client_id = $2", owner_id, client_id).fetch_optional(db).await?)
}
pub async fn add(tx: &mut Tx, api: &Api, client_id: Option<&str>) -> Res<()> {
    let rev = tx.user(&api.owner_id).await?;
    let sql = "INSERT INTO apis (id, owner_id, name, protocol, base_url, key, keyed_at, models, chosen, balance_from, created_at, rev, client_id) \
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$7,$11,$12)";
    q!(
        sql,
        &api.id,
        &api.owner_id,
        &api.name,
        api.protocol.as_str(),
        &api.base_url,
        &api.key,
        api.keyed_at,
        &api.models,
        &api.chosen,
        &api.balance_from,
        rev,
        client_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
pub async fn save(tx: &mut Tx, api: &Api) -> Res<()> {
    let sql = "UPDATE apis SET name = $2, protocol = $3, base_url = $4, key = $5, keyed_at = $6, models = $7, chosen = $8, enabled = $9, balance_from = $10, balance = $11 WHERE id = $1";
    q!(
        sql,
        &api.id,
        &api.name,
        api.protocol.as_str(),
        &api.base_url,
        &api.key,
        api.keyed_at,
        &api.models,
        &api.chosen,
        api.enabled,
        &api.balance_from,
        &api.balance
    )
    .execute(&mut **tx)
    .await?;
    seen_anew(tx, api).await
}
/// Nothing that could open it again is kept, only its name for what was used.
pub async fn remove(tx: &mut Tx, api: &Api) -> Res<()> {
    q!("UPDATE apis SET deleted_at = $2, key = '', models = '[]', chosen = NULL, balance_from = NULL, balance = NULL, problem = NULL, detail = NULL WHERE id = $1", &api.id, now())
        .execute(&mut **tx)
        .await?;
    seen_anew(tx, api).await
}
pub async fn set_problem(tx: &mut Tx, api: &Api, trouble: Option<(&str, &str)>) -> Res<()> {
    let (problem, detail) = trouble.unzip();
    let sql = "UPDATE apis SET problem = $2, detail = $3 WHERE id = $1 AND keyed_at = $4 AND deleted_at IS NULL AND (problem, detail) IS DISTINCT FROM ($2::text, $3::text)";
    let rev = tx.user(&api.owner_id).await?;
    if q!(sql, &api.id, problem, detail, api.keyed_at).execute(&mut **tx).await?.rows_affected() > 0 {
        q!("UPDATE apis SET rev = $2 WHERE id = $1", &api.id, rev).execute(&mut **tx).await?;
    }
    Ok(())
}
pub async fn set_balance(tx: &mut Tx, api: &Api, balance: &Balance) -> Res<()> {
    let rev = tx.user(&api.owner_id).await?;
    let sql = "UPDATE apis SET balance = $2, rev = $3 WHERE id = $1 AND keyed_at = $4 AND deleted_at IS NULL";
    q!(sql, &api.id, Json(balance), rev, api.keyed_at).execute(&mut **tx).await?;
    Ok(())
}
/// A model turned out not to take pictures or tools.
pub async fn learn(tx: &mut Tx, api: &Api, model: &str, what: &str) -> Res<()> {
    let sql = "UPDATE apis SET models = (SELECT jsonb_agg(CASE WHEN m->>'id' = $2 THEN m || jsonb_build_object($3::text, false) ELSE m END ORDER BY n) \
               FROM jsonb_array_elements(models) WITH ORDINALITY x (m, n)) WHERE id = $1 AND keyed_at = $4 AND models <> '[]'";
    q!(sql, &api.id, model, what, api.keyed_at).execute(&mut **tx).await?;
    seen_anew(tx, api).await
}

// ---- once administrators could let others use theirs

pub async fn granted(db: &Db) -> Res<Vec<(String, String)>> {
    Ok(qa!("SELECT api_id, user_id FROM api_grants WHERE revoked_at IS NULL ORDER BY user_id, api_id").fetch_all(db).await?)
}
/// `None`: it had ended before. Inside: the models it was limited to.
pub async fn end_grant(tx: &mut Tx, api_id: &str, user_id: &str) -> Res<Option<Option<Json<Vec<String>>>>> {
    let rev = tx.user(user_id).await?;
    let sql = "UPDATE api_grants SET revoked_at = $3, rev = $4 WHERE api_id = $1 AND user_id = $2 AND revoked_at IS NULL RETURNING models";
    Ok(qs!(sql, api_id, user_id, now(), rev).fetch_optional(&mut **tx).await?)
}

// ---- what was used

pub async fn add_usage(tx: &mut Tx, u: &Usage<'_>) -> Res<()> {
    let sql = "INSERT INTO api_usage (run_id, api_id, payer_id, asked_by, bot_id, model, input, output, cached, at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT DO NOTHING";
    q!(sql, u.run_id, u.api_id, u.payer_id, u.asked_by, u.bot_id, u.model, u.input, u.output, u.cached, now()).execute(&mut **tx).await?;
    Ok(())
}
/// One row for each model, Bot and person. Of what others do with one's API one sees who and how much, not with which Bot or for whom.
pub async fn usage(db: &Db, user_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('api_id', api_id, 'api', api, 'mine', mine, 'model', model, 'user_id', who, 'bot_id', bot, 'runs', count(*), 'unknown', count(*) FILTER (WHERE input IS NULL), \
               'input', coalesce(sum(input), 0), 'output', coalesce(sum(output), 0), 'cached', coalesce(sum(cached), 0)) FROM \
               (SELECT u.api_id, a.name AS api, a.owner_id = $1 AS mine, u.model, u.input, u.output, u.cached, \
                CASE WHEN payer_id = $1 THEN asked_by ELSE payer_id END AS who, CASE WHEN payer_id = $1 THEN bot_id END AS bot \
                FROM api_usage u JOIN apis a ON a.id = u.api_id WHERE (u.payer_id = $1 OR a.owner_id = $1) AND u.at >= $2) x GROUP BY api_id, api, mine, model, who, bot";
    Ok(qs!(sql, user_id, since).fetch_all(db).await?)
}

impl std::fmt::Debug for Api {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&json!({"id": self.id, "name": self.name}).to_string())
    }
}
