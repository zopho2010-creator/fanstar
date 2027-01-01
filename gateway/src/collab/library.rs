//! Where the library meets Bots and computers: importing, proposing, and what a Bot really has.
use std::collections::BTreeSet;

use base64::{Engine, engine::general_purpose::STANDARD};
use fan_protocol::Permission;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{team, work};
use crate::{
    bots::{self, Draft},
    identity::User,
    library::{self, Body, New, Plan},
    machines::{self, Machine},
    platform::{App, Fail, Res, Tx, not_found},
    runs::{self, Run},
};

/// The pack of a Bot is there. The owner is locked by the caller.
pub(super) async fn fits(tx: &mut Tx, owner_id: &str, draft: &Draft) -> Res<()> {
    match draft.pack_id.as_deref() {
        Some(id) if library::pack(tx, owner_id, id).await?.is_removed() => Err(not_found()),
        _ => Ok(()),
    }
}
/// What a Bot may do without being asked, among the modes its Harness has. When it has none as narrow as that, the computer
/// refuses what goes beyond it.
pub(super) fn permission(wanted: Permission, offered: &[Permission]) -> Permission {
    offered.iter().copied().filter(|p| *p <= wanted).max().unwrap_or(wanted)
}

pub async fn save_pack(app: &App, user: &User, id: Option<&str>, plan: Plan) -> Res<String> {
    let mut tx = Tx::begin(&app.db).await?;
    let saved = library::save_pack(&mut tx, &user.id, id, plan).await?;
    let bots = bots::with_pack(&mut tx, &user.id, &saved).await?;
    team::touch(&mut tx, &bots).await?;
    tx.commit().await?;
    Ok(saved)
}
pub async fn remove_pack(app: &App, user: &User, id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    library::remove_pack(&mut tx, &user.id, id).await?;
    if !bots::with_pack(&mut tx, &user.id, id).await?.is_empty() {
        return Err(Fail::new(409, "in_use", "仍有 Bot 在使用，请先为其更换能力包"));
    }
    tx.commit().await
}

/// Where new abilities go besides the library.
#[derive(Default, Deserialize)]
pub struct Into {
    pub pack_id: Option<String>,
    /// Into the pack of this Bot. One without a pack gets a new one.
    pub bot_id: Option<String>,
}
/// Says into which pack they went.
async fn put(tx: &mut Tx, user: &User, into: &Into, items: &[String]) -> Res<Option<String>> {
    let Some(bot_id) = &into.bot_id else {
        let Some(pack) = &into.pack_id else { return Ok(None) };
        let pack = library::add_to_pack(tx, &user.id, Some(pack), "", items).await?;
        let bots = bots::with_pack(tx, &user.id, &pack).await?;
        team::touch(tx, &bots).await?;
        return Ok(Some(pack));
    };
    tx.user(&user.id).await?;
    let bot = bots::get(tx, bot_id).await?;
    if bot.owner_id != user.id {
        return Err(not_found());
    }
    let had = into.pack_id.clone().or(bot.pack_id.clone());
    let pack = library::add_to_pack(tx, &user.id, had.as_deref(), &bot.name, items).await?;
    if bot.pack_id.as_ref() != Some(&pack) {
        bots::set_pack(tx, &user.id, bot_id, &pack).await?;
    }
    let bots = bots::with_pack(tx, &user.id, &pack).await?;
    team::touch(tx, &bots).await?;
    Ok(Some(pack))
}
/// What is in the library already.
pub async fn give(app: &App, user: &User, into: &Into, items: &[String]) -> Res<Option<String>> {
    let mut tx = Tx::begin(&app.db).await?;
    let pack = put(&mut tx, user, into, items).await?;
    tx.commit().await?;
    Ok(pack)
}

// ---- computers

#[derive(Deserialize)]
struct Found {
    #[serde(default)]
    name: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    license: String,
    /// The repository it comes from; empty when the computer cannot tell.
    #[serde(default)]
    source: String,
    only_for: Option<String>,
    body: Body,
}
/// Copies what the owner chose on a computer into the library. The originals stay as they are. `unlicensed`: the owner knows
/// that some of them do not say who may copy them.
pub async fn import(app: &App, user: &User, machine_id: &str, ids: &[String], unlicensed: bool, into: &Into) -> Res<Value> {
    let machine = machines::mine(app, &user.id, machine_id).await?;
    let mut answer = machines::ask(app, &machine, "library.take", json!({"ids": ids})).await?;
    let found: Vec<Found> =
        serde_json::from_value(answer["items"].take()).map_err(|_| Fail::new(502, "strange_answer", "电脑返回的内容无法识别"))?;
    let different: BTreeSet<&String> = ids.iter().collect();
    if found.len() != different.len() {
        return Err(Fail::new(409, "changed", "电脑上的内容已变更，请重新选择"));
    }
    take_in(app, user, &machine.name, found, unlicensed, into).await
}
async fn take_in(app: &App, user: &User, from: &str, found: Vec<Found>, unlicensed: bool, into: &Into) -> Res<Value> {
    // A server is only the way it is started; a skill is somebody's text.
    let unclear: Vec<&str> =
        found.iter().filter(|f| !matches!(f.body, Body::Launch(_)) && f.license.is_empty()).map(|f| &*f.name).collect();
    if !unlicensed && !unclear.is_empty() {
        return Err(Fail::new(409, "no_license", format!("{} 未声明许可证，请确认可用后再导入", unclear.join("、"))));
    }
    let mut tx = Tx::begin(&app.db).await?;
    let mut out = Vec::new();
    for f in found {
        let new = New {
            name: &f.name,
            about: &f.about,
            license: &f.license,
            source: if f.source.is_empty() { from } else { &f.source },
            only_for: f.only_for.as_deref(),
            looks: false,
            body: f.body,
            proposed: None,
        };
        out.push(library::add(&mut tx, &user.id, new).await?);
    }
    let pack = put(&mut tx, user, into, &out).await?;
    tx.commit().await?;
    Ok(json!({"ids": out, "pack_id": pack}))
}

/// A skill of the computer that a Bot of this owner used in a run.
async fn used(app: &App, user: &User, run_id: &str, name: &str) -> Res<(Machine, Value)> {
    let run = runs::get(app, run_id).await?.ok_or_else(not_found)?;
    bots::mine(app, &user.id, &run.bot_id).await?;
    let paths = runs::paths_of_skill(app, run_id, name).await?.ok_or_else(not_found)?;
    let (machine, bot, mut args) = work::workplace(app, user, &run.chat_id, &run.bot_id).await?;
    (args["name"], args["paths"], args["harness"]) = (json!(name), json!(paths), json!(bot.harness));
    let found = machines::ask(app, &machine, "library.find", args).await?;
    Ok((machine, found))
}
/// What it is, before the owner decides.
pub async fn look_at_used(app: &App, user: &User, run_id: &str, name: &str) -> Res<Value> {
    let (machine, mut found) = used(app, user, run_id, name).await?;
    let main = found["body"]["files"].as_array().into_iter().flatten().find(|f| f["path"] == fan_protocol::kit::SKILL);
    let text = main.and_then(|f| STANDARD.decode(f["data"].as_str()?).ok()).map(|t| String::from_utf8_lossy(&t).into_owned());
    found["text"] = json!(text.unwrap_or_default());
    if found["source"] == "" {
        found["source"] = json!(machine.name);
    }
    if let Some(found) = found.as_object_mut() {
        found.remove("body");
    }
    Ok(found)
}
/// `seen`: what the owner looked at. Anything else is not taken in.
pub async fn keep_used(app: &App, user: &User, run_id: &str, name: &str, seen: &str, unlicensed: bool, into: &Into) -> Res<Value> {
    let (machine, found) = used(app, user, run_id, name).await?;
    if found["id"] != seen || !found["wrong"].is_null() {
        return Err(Fail::new(409, "changed", "电脑上的内容已变更，请重新查看"));
    }
    let found: Found = serde_json::from_value(found).map_err(|_| Fail::new(502, "strange_answer", "电脑返回的内容无法识别"))?;
    take_in(app, user, &machine.name, vec![found], unlicensed, into).await
}
/// The abilities that cannot be used on this computer yet, and why.
pub async fn missing_on(app: &App, user: &User, machine_id: &str) -> Res<Value> {
    let machine = machines::mine(app, &user.id, machine_id).await?;
    let mut missing = Vec::new();
    for ability in library::abilities(&mut *app.db.acquire().await?, &user.id, 0).await? {
        let unset = |s: &Value| (s["set"] == false).then(|| s["name"].as_str().unwrap_or_default().to_owned());
        let names: Vec<String> = ability["secrets"].as_array().into_iter().flatten().filter_map(unset).collect();
        if !names.is_empty() && ability["removed"] != true && ability["proposed_by"].is_null() {
            missing.push(json!({"id": ability["id"], "reason": "secret", "text": format!("缺少密钥 {}", names.join("、"))}));
        }
    }
    let programs = library::programs(app, &user.id).await?;
    if !programs.is_empty() {
        let answer = machines::ask(app, &machine, "library.check", json!({"programs": programs})).await?;
        let known =
            |id: &Value| programs.get(id.as_str()?).map(|p| json!({"id": id, "reason": "program", "text": format!("这台电脑上没有 {p}")}));
        missing.extend(answer["missing"].as_array().into_iter().flatten().filter_map(known));
    }
    Ok(json!({"missing": missing}))
}

// ---- what a Bot has

/// What it can do, for its card: the pack, what its Harness reported the last time it worked for its owner, and what does not work.
pub async fn inventory(app: &App, user: &User, bot_id: &str) -> Res<Value> {
    let bot = bots::mine(app, &user.id, bot_id).await?;
    let pack = match &bot.pack_id {
        Some(id) => Some(library::pack(&mut *app.db.acquire().await?, &user.id, id).await?),
        None => None,
    };
    let (Some(machine_id), Some(harness_id)) = (&bot.machine_id, &bot.harness) else {
        return Err(Fail::new(409, "no_computer", "该 Bot 不在电脑上运行"));
    };
    let machine = machines::get(app, machine_id).await?;
    let wanted = bots::permission(&bot.permission)?;
    let now = machine.harness(harness_id).map_or(wanted, |h| permission(wanted, &h.permissions));
    let mut out = runs::last_inventory(app, bot_id, &user.id).await?.unwrap_or_else(|| json!({"inventory": null}));
    let items = out["inventory"]["items"].as_array().cloned().unwrap_or_default();

    let mut problems = Vec::new();
    for item in items.iter().filter(|i| i["source"] == "pack" && !["ready", "unknown"].contains(&i["state"].as_str().unwrap_or_default())) {
        let word = |name: &str| item[name].as_str().unwrap_or_default();
        problems.push(json!({"code": word("state"), "kind": word("kind"), "name": word("name"), "text": format!("{} 无法使用：{}", word("name"), word("note"))}));
    }
    // What the user allowed in the settings of the Harness itself is not asked about.
    let own = |i: &&Value| {
        ["mcp", "app"].contains(&i["kind"].as_str().unwrap_or_default())
            && ["machine", "account"].contains(&i["source"].as_str().unwrap_or_default())
            && i["state"] == "ready"
    };
    if now == Permission::Read && items.iter().any(|i| own(&i)) {
        problems.push(json!({"code": "own_servers", "text": "如程序自身的设置已放行其 MCP 和应用，只读模式无法拦截"}));
    }
    out["pack"] = json!(pack.map(|p| json!({"id": p.id, "name": p.plan.name})));
    (out["permission"], out["problems"]) = (json!(now), json!(problems));
    Ok(out)
}
/// What it had in one run.
pub async fn inventory_of_run(app: &App, user: &User, run_id: &str) -> Res<Value> {
    let run = runs::get(app, run_id).await?.ok_or_else(not_found)?;
    bots::mine(app, &user.id, &run.bot_id).await?;
    Ok(json!({"inventory": runs::inventory(app, run_id).await?}))
}

// ---- Bots propose

#[derive(Deserialize)]
struct Proposal {
    #[serde(default)]
    name: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    why: String,
    skill: Option<String>,
    launch: Option<Value>,
}
/// It waits in the library of its owner, and nobody can use it before the owner takes it in.
pub(super) async fn propose(app: &App, run: &Run, args: Value) -> Res<String> {
    let wrong = |why: String| Fail::new(422, "invalid", why);
    let want: Proposal = serde_json::from_value(args).map_err(|e| wrong(format!("参数不对：{e}")))?;
    let bot = bots::find(app, &run.bot_id).await?;
    if bot.owner_id != run.requested_by {
        return Err(Fail::new(403, "owner_only", "只有主人找你时才能提议"));
    }
    let body = match (want.skill, want.launch) {
        (Some(text), None) => Body::Text(text),
        (None, Some(launch)) => Body::Launch(serde_json::from_value(launch).map_err(|e| wrong(format!("launch 不对：{e}")))?),
        _ => return Err(wrong("skill 和 launch 写一个".into())),
    };
    let mut tx = Tx::begin(&app.db).await?;
    let new = New {
        name: &want.name,
        about: &want.about,
        license: "",
        source: &bot.name,
        only_for: None,
        looks: false,
        body,
        proposed: Some((&bot.id, &want.why)),
    };
    library::add(&mut tx, &bot.owner_id, new).await?;
    tx.commit().await?;
    Ok("已经提议。请对方到“我 → 能力包”里接受，接受以后才能用。".into())
}

#[cfg(test)]
mod tests {
    use super::permission;
    use fan_protocol::Permission::{Ask, Edits, Full, Read};

    #[test]
    fn never_more_than_wanted() {
        assert_eq!(permission(Full, &[Read, Ask, Edits, Full]), Full);
        assert_eq!(permission(Edits, &[Ask, Full]), Ask);
        assert_eq!(permission(Read, &[Ask, Full]), Read);
    }
}
