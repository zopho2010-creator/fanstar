//! Model APIs and the Bots that use them: what a Bot works with, and what follows when an API changes or is taken away.
use std::collections::HashSet;

use fan_protocol::{ApiAccess, Choice, Harness, Permission, ToHost};
use serde_json::{Value, json};

use super::team;
use crate::{
    bots::{self, Bot, Draft as BotDraft, Profile},
    identity::{self, User},
    machines::{self, Machine, Share},
    models::{self, Api, Draft, Found, Right},
    platform::{App, Conn, Fail, MINUTE, Res, Tx},
    runs,
};

// ---- what a Bot works with

/// Where a Bot works, as its owner has chosen it.
pub struct Chosen<'a> {
    pub owner_id: &'a str,
    pub machine_id: Option<&'a str>,
    pub harness: Option<&'a str>,
    pub api_id: Option<&'a str>,
}
impl<'a> Chosen<'a> {
    pub fn of(bot: &'a Bot) -> Self {
        Self {
            owner_id: &bot.owner_id,
            machine_id: bot.machine_id.as_deref(),
            harness: bot.harness.as_deref(),
            api_id: bot.api_id.as_deref(),
        }
    }
    pub fn shown(p: &'a Profile) -> Self {
        Self { owner_id: &p.owner_id, machine_id: p.machine_id.as_deref(), harness: p.harness.as_deref(), api_id: p.api_id.as_deref() }
    }
    pub fn draft(owner_id: &'a str, d: &'a BotDraft) -> Self {
        Self { owner_id, machine_id: d.machine_id.as_deref(), harness: d.harness.as_deref(), api_id: d.api_id.as_deref() }
    }
}

/// What that means at the moment.
pub struct Means {
    pub machine: Option<Machine>,
    pub right: Option<Right>,
    /// What can be chosen and done. A Bot without a computer has this too, so everything else treats all Bots alike.
    pub harness: Option<Harness>,
    /// On the computer of somebody else: what that one allows, as long as it is shared.
    pub share: Option<Share>,
    /// Why it cannot work, although its computer may be there.
    pub off: Option<&'static str>,
}

pub async fn means(conn: &mut Conn, chosen: Chosen<'_>) -> Res<Means> {
    let machine = match chosen.machine_id {
        Some(id) => machines::many(&mut *conn, &[id.to_owned()]).await?.pop(),
        None => None,
    };
    let own = machine.as_ref().zip(chosen.harness).and_then(|(m, id)| m.harness(id)).cloned();
    let (mut share, mut off, mut lent) = (None, None, false);
    if let Some(machine) = machine.as_ref().filter(|m| m.owner_id != chosen.owner_id) {
        lent = true;
        share = machines::share(&mut *conn, &machine.id, chosen.owner_id).await?;
        off = lent_off(share.as_ref(), chosen.harness, own.as_ref(), identity::is_enabled(&mut *conn, &machine.owner_id).await?);
    }
    let Some(api_id) = chosen.api_id else { return Ok(Means { machine, right: None, harness: own, share, off }) };
    let Some(right) = models::right(&mut *conn, api_id, chosen.owner_id).await? else {
        return Ok(Means { machine, right: None, harness: None, share, off: off.or(Some("api_deleted")) });
    };
    off = off.or(right.off);
    let offered = right.models.iter().map(|m| Choice { id: m.id.clone(), name: m.name.clone(), group: String::new() }).collect();
    let harness = if chosen.machine_id.is_some() {
        // The key goes to that computer, so it has to be one's own.
        if lent || own.as_ref().is_some_and(|h| !h.apis.iter().any(|p| p == right.api.protocol.as_str())) {
            off = off.or(Some("api_unfit"));
        }
        own.map(|h| Harness { models: offered, model: None, efforts: vec![], effort: None, ..h })
    } else {
        Some(Harness {
            id: "api".into(),
            name: "模型 API".into(),
            version: String::new(),
            state: "ready".into(),
            note: String::new(),
            models: offered,
            model: None,
            efforts: vec![],
            effort: None,
            permissions: vec![Permission::Read],
            steer: false,
            ranges: true,
            rooms: false,
            apis: vec![],
            ..Harness::default()
        })
    };
    Ok(Means { machine, right: Some(right), harness, share, off })
}
/// Why a Bot cannot work on the computer of a friend.
fn lent_off(share: Option<&Share>, chosen: Option<&str>, harness: Option<&Harness>, enabled: bool) -> Option<&'static str> {
    let share = share.filter(|s| enabled && s.harnesses.iter().any(|h| Some(h.as_str()) == chosen));
    match share {
        None => Some("not_shared"),
        // It would not keep to the limits.
        Some(share) if share.level != "commands" && harness.is_some_and(|h| !h.ranges) => Some("no_ranges"),
        Some(_) => None,
    }
}

/// It can do what is chosen.
pub async fn check(app: &App, user: &User, draft: &BotDraft) -> Res<Option<Machine>> {
    let mut conn = app.db.acquire().await?;
    if let Some(id) = &draft.machine_id
        && machines::share(&mut conn, id, &user.id).await?.is_none()
    {
        machines::mine(app, &user.id, id).await?;
    }
    let means = means(&mut conn, Chosen::draft(&user.id, draft)).await?;
    if let Some(off) = means.off {
        let text = match off {
            "api_unfit" => "该程序不支持此模型 API",
            "not_shared" => "好友未分享该程序",
            "no_ranges" => "该程序无法限制文件范围，好友未允许运行命令",
            _ => "该模型 API 当前不可用",
        };
        return Err(Fail::new(409, off, text));
    }
    can_do(&means, draft)?;
    Ok(means.machine)
}
pub fn can_do(means: &Means, draft: &BotDraft) -> Res<()> {
    let harness = means.harness.as_ref().ok_or_else(|| Fail::new(400, "no_harness", "这台电脑上未安装该程序"))?;
    let known = |choices: &[Choice], id: &Option<String>| id.as_ref().is_none_or(|id| choices.iter().any(|c| c.id == *id));
    if !known(&harness.models, &draft.model) || !known(&harness.efforts, &draft.effort) {
        return Err(Fail::new(400, "bad_model", "模型或推理强度无效"));
    }
    if draft.api_id.is_some() && draft.model.is_none() {
        return Err(Fail::new(400, "bad_model", "请选择模型"));
    }
    if !harness.permissions.contains(&bots::permission(&draft.permission)?) {
        return Err(Fail::new(400, "bad_permission", format!("{} 不支持这种权限", harness.name)));
    }
    Ok(())
}

/// The key goes along only with a run that has not begun yet, and is written down nowhere on the way.
pub async fn orders(app: &App, machine_id: &str, known: &std::collections::BTreeMap<String, i64>) -> Res<Vec<(i64, ToHost)>> {
    let mut orders = runs::orders(app, machine_id, known).await?;
    for (_, order) in &mut orders {
        let ToHost::Run { run_id, spec, api, stop: false, .. } = order else { continue };
        if spec.api.is_none() {
            continue;
        }
        let run = runs::get(app, run_id).await?.filter(|r| r.state == "starting");
        let Some((run, id)) = run.as_ref().and_then(|r| Some((r, r.api_id.as_deref()?))) else { continue };
        let mut conn = app.db.acquire().await?;
        let right = models::right(&mut conn, id, &run.billed_to).await?.filter(|r| r.off.is_none());
        if let Some(right) = right {
            let access = models::access(app, &right.api)?;
            *api = Some(ApiAccess { protocol: access.protocol.as_str().into(), base_url: access.base_url, key: access.key });
        }
    }
    Ok(orders)
}

// ---- what its owner does

const TESTS: i64 = 40;
async fn limit(app: &App, user: &User) -> Res<()> {
    identity::limit(app, &format!("api-test:{}", user.id), TESTS, 10 * MINUTE).await
}

/// Look whether it works, without keeping anything.
pub async fn test(app: &App, user: &User, id: Option<&str>, draft: &Draft) -> Res<Value> {
    limit(app, user).await?;
    let old = match id {
        Some(id) => Some(models::mine(app, &user.id, id).await?),
        None => None,
    };
    let found = models::probe(app, draft, old.as_ref()).await?;
    Ok(json!({"base_url": found.base_url, "models": found.models, "open": found.open}))
}
pub async fn add(app: &App, user: &User, draft: &Draft) -> Res<String> {
    models::check(draft)?;
    if let Some(id) = models::added(&mut *app.db.acquire().await?, &user.id, draft).await? {
        return Ok(id);
    }
    limit(app, user).await?;
    let found = models::probe(app, draft, None).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(&user.id).await?;
    if let Some(id) = models::added(&mut tx, &user.id, draft).await? {
        return Ok(id);
    }
    let id = models::save(app, &mut tx, &user.id, draft, &found, None).await?;
    tx.commit().await?;
    Ok(id)
}

/// Its owner and the Bots that use it are locked and read it again. With `stop` none goes on using it.
/// It comes back as it is now: somebody else may have changed it since it was read.
async fn change(app: &App, api: &Api, stop: bool, bots: &[String]) -> Res<(Tx, Api)> {
    let mut active = Vec::new();
    if stop {
        for bot in bots {
            active.extend(runs::active_of_bot(app, bot).await?.into_iter().filter(|r| r.api_id.as_deref() == Some(&api.id)));
        }
    }
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(&api.owner_id).await?;
    team::touch(&mut tx, bots).await?;
    for run in active {
        runs::stop(&mut tx, &run, None, false).await?;
    }
    let api = models::again(&mut tx, api).await?;
    Ok((tx, api))
}

fn typed(api: &Api) -> Vec<String> {
    api.models.iter().filter(|m| m.typed).map(|m| m.id.clone()).collect()
}
fn as_draft(api: &Api) -> Draft {
    Draft {
        name: api.name.clone(),
        protocol: api.protocol,
        base_url: api.base_url.clone(),
        key: None,
        typed: typed(api),
        chosen: api.chosen.as_ref().map(|c| c.0.clone()),
        balance_from: api.balance_from.as_ref().map(|b| b.0.clone()),
        client_id: None,
    }
}
pub async fn edit(app: &App, user: &User, id: &str, draft: &Draft) -> Res<()> {
    models::check(draft)?;
    let old = models::mine(app, &user.id, id).await?;
    let before = as_draft(&old);
    let same = draft.key.is_none() && draft.protocol == before.protocol && draft.base_url == before.base_url && draft.typed == before.typed;
    let found = if same {
        Found { base_url: old.base_url.clone(), models: old.models.0.clone(), open: true }
    } else {
        limit(app, user).await?;
        models::probe(app, draft, Some(&old)).await?
    };
    let bots = bots::on_api(app, id, None).await?;
    let (mut tx, old) = change(app, &old, false, &bots).await?;
    models::save(app, &mut tx, &user.id, draft, &found, Some(old)).await?;
    tx.commit().await
}
/// Read the list of models again.
pub async fn refresh(app: &App, user: &User, id: &str) -> Res<Value> {
    limit(app, user).await?;
    let old = models::mine(app, &user.id, id).await?;
    let draft = as_draft(&old);
    let found = match models::probe(app, &draft, Some(&old)).await {
        Ok(found) => found,
        Err(fail) => {
            if fail.code == "bad_key" {
                let mut tx = Tx::begin(&app.db).await?;
                models::set_problem(&mut tx, &old, Some(("bad_key", fail.detail.as_deref().unwrap_or_default()))).await?;
                tx.commit().await?;
            }
            return Err(fail);
        }
    };
    let bots = bots::on_api(app, id, None).await?;
    let (mut tx, old) = change(app, &old, false, &bots).await?;
    models::save(app, &mut tx, &user.id, &as_draft(&old), &found, Some(old)).await?;
    tx.commit().await?;
    Ok(json!({"models": found.models.len(), "open": found.open}))
}
pub async fn enable(app: &App, user: &User, id: &str, enabled: bool) -> Res<()> {
    let api = models::mine(app, &user.id, id).await?;
    let bots = bots::on_api(app, id, None).await?;
    let (mut tx, mut api) = change(app, &api, !enabled, &bots).await?;
    models::set_enabled(&mut tx, &mut api, enabled).await?;
    tx.commit().await
}
/// Its Bots stay and say that their API is gone, until another one is chosen for them.
pub async fn remove(app: &App, user: &User, id: &str) -> Res<()> {
    let api = models::mine(app, &user.id, id).await?;
    let bots = bots::on_api(app, id, None).await?;
    let (mut tx, api) = change(app, &api, true, &bots).await?;
    models::remove(&mut tx, &api).await?;
    tx.commit().await
}
/// Who uses it, before something is done to it.
pub async fn about(app: &App, user: &User, id: &str) -> Res<Value> {
    models::mine(app, &user.id, id).await?;
    Ok(json!({"bots": bots::on_api(app, id, None).await?.len(), "of_others": 0, "users": []}))
}
/// What is left, read again when it is old. An API that does not tell keeps what was known.
pub async fn left(app: &App, api: &models::Api) -> Option<models::Balance> {
    let known = api.balance.as_ref().map(|b| b.0.clone());
    let now = crate::platform::now();
    if !api.enabled || known.as_ref().is_some_and(|b| b.at > now - 10 * MINUTE) {
        return known;
    }
    if identity::limit(app, &format!("api-balance-seen:{}", api.id), 6, 10 * MINUTE).await.is_err() {
        return known;
    }
    let Ok(balance) = models::read_balance(app, api).await else { return known };
    let kept = async {
        let mut tx = Tx::begin(&app.db).await?;
        models::set_balance(&mut tx, api, &balance).await?;
        tx.commit().await
    };
    if let Err(e) = kept.await {
        tracing::warn!("balance not kept: {}", e.message);
    }
    Some(balance)
}
/// Asked for when the page is looked at, so it is read again only after a moment.
pub async fn balance(app: &App, user: &User, id: &str, now: bool) -> Res<()> {
    let api = models::mine(app, &user.id, id).await?;
    let fresh = api.balance.as_ref().is_some_and(|b| b.at > crate::platform::now() - if now { 2_000 } else { MINUTE });
    if fresh || !api.enabled {
        return Ok(());
    }
    identity::limit(app, &format!("api-balance:{id}"), 20, 10 * MINUTE).await?;
    let balance = models::read_balance(app, &api).await?;
    let mut tx = Tx::begin(&app.db).await?;
    models::set_balance(&mut tx, &api, &balance).await?;
    tx.commit().await
}

// ---- once administrators could let others use theirs

/// Whoever could use the API of an administrator gets one of their own that is the same, and their Bots go on with it.
/// Done when a gateway starts; afterwards nothing is left to do.
pub async fn settle_grants(app: &App) -> Res<()> {
    for (from, user_id) in models::granted(app).await? {
        let bots = bots::on_api(app, &from, Some(&user_id)).await?;
        let mut tx = Tx::begin(&app.db).await?;
        tx.user(&user_id).await?;
        if let Some(own) = models::make_own(app, &mut tx, &from, &user_id).await? {
            bots::move_api(&mut tx, &user_id, &from, &own).await?;
            team::touch(&mut tx, &bots).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

// ---- what was used

pub async fn usage(app: &App, user: &User, since: i64) -> Res<Value> {
    let rows = models::usage(app, &user.id, since).await?;
    let people: HashSet<String> = rows.iter().filter_map(|r| r["user_id"].as_str()).map(str::to_owned).collect();
    let mut conn = app.db.acquire().await?;
    let people = identity::people(&mut conn, &people.into_iter().collect::<Vec<_>>()).await?;
    Ok(json!({"rows": rows, "people": people}))
}
