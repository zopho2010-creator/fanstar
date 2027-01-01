//! A pack holds skills and MCP servers, nothing else. Several Bots can have the same one.
use fan_protocol::{
    Kit,
    kit::{Server, SkillRef},
};
use serde::{Deserialize, Serialize};

use super::{Ability, builtin, short, store, wrong};
use crate::platform::{Conn, Fail, Res, Tx, new_id, not_found};

/// What the owner puts together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub name: String,
    #[serde(default)]
    pub items: Vec<String>,
}
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Pack {
    pub id: String,
    removed_at: Option<i64>,
    #[serde(flatten)]
    pub plan: Plan,
}

impl Pack {
    /// Archived Bots still have it.
    pub fn is_removed(&self) -> bool {
        self.removed_at.is_some()
    }
}

pub async fn pack(conn: &mut Conn, owner_id: &str, id: &str) -> Res<Pack> {
    store::pack(conn, owner_id, id).await?.ok_or_else(not_found)
}
async fn abilities_of(conn: &mut Conn, owner_id: &str, ids: &[String]) -> Res<Vec<Ability>> {
    let own = builtin::ABILITIES.iter().filter(|a| ids.contains(&a.id)).cloned();
    Ok(own.chain(store::some(conn, owner_id, ids).await?).collect())
}
/// The abilities of a pack in the versions used now.
pub async fn kit_of(conn: &mut Conn, owner_id: &str, pack: &Pack) -> Res<Kit> {
    let mut kit = Kit::default();
    for a in abilities_of(conn, owner_id, &pack.plan.items).await? {
        if a.kind == "skill" {
            kit.skills.push(SkillRef { name: a.name, hash: a.hash });
        } else {
            kit.servers.push(Server { id: a.id, name: a.name, looks: a.looks, launch: serde_json::from_value(a.body.0)? });
        }
    }
    Ok(kit)
}

fn tidy(mut plan: Plan) -> Res<Plan> {
    plan.name = short(&plan.name, 30);
    plan.items.sort();
    plan.items.dedup();
    if plan.name.is_empty() {
        return Err(wrong("请写名称"));
    }
    if plan.items.len() > 50 {
        return Err(wrong("一个能力包最多装 50 个"));
    }
    Ok(plan)
}

/// `None` as the id makes a new one; asked for twice, it is made once.
pub async fn save_pack(tx: &mut Tx, owner_id: &str, id: Option<&str>, plan: Plan) -> Res<String> {
    let plan = tidy(plan)?;
    let rev = tx.user(owner_id).await?;
    if let Some(id) = id {
        store::pack(&mut **tx, owner_id, id).await?.filter(|p| !p.is_removed()).ok_or_else(not_found)?;
    }
    let found = abilities_of(tx, owner_id, &plan.items).await?;
    if found.len() != plan.items.len() {
        return Err(not_found());
    }
    let mut names: Vec<(&str, &str)> = found.iter().map(|a| (&*a.kind, &*a.name)).collect();
    names.sort_unstable();
    if let Some(twice) = names.windows(2).find(|w| w[0] == w[1]) {
        return Err(wrong(format!("存在两个同名的 {}，只能选择一个", twice[0].1)));
    }
    let same = store::pack_named(tx, owner_id, &plan.name).await?.filter(|p| id != Some(&*p.id));
    if let Some(same) = same.as_ref().filter(|p| id.is_none() && p.plan == plan) {
        return Ok(same.id.clone());
    }
    if same.is_some() {
        return Err(Fail::new(409, "name_taken", "已有同名的能力包"));
    }
    let id = id.map_or_else(|| new_id("pk"), str::to_owned);
    store::save_pack(tx, owner_id, &id, &plan, rev).await?;
    Ok(id)
}
/// More for a pack, or for a new one that is called `name` or like it.
pub async fn add_to_pack(tx: &mut Tx, owner_id: &str, id: Option<&str>, name: &str, items: &[String]) -> Res<String> {
    let plan = match id {
        Some(id) => store::pack(&mut **tx, owner_id, id).await?.filter(|p| !p.is_removed()).ok_or_else(not_found)?.plan,
        None => {
            tx.user(owner_id).await?;
            let mut free = short(name, 27);
            for n in 2..100 {
                if store::pack_named(tx, owner_id, &free).await?.is_none() {
                    break;
                }
                free = format!("{} {n}", short(name, 27));
            }
            Plan { name: free, items: vec![] }
        }
    };
    let items = plan.items.iter().chain(items).cloned().collect();
    save_pack(tx, owner_id, id, Plan { items, ..plan }).await
}
/// The caller made sure that no Bot uses it.
pub async fn remove_pack(tx: &mut Tx, owner_id: &str, id: &str) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    if store::remove_pack(tx, owner_id, id, rev).await? { Ok(()) } else { Err(not_found()) }
}
