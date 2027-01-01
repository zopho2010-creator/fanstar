//! How the installation does, for administrators: numbers only, never what was said.
use serde_json::{Value, json};

use crate::{
    identity::{self, User},
    machines,
    platform::{App, DAY, Res, now, push, stats},
    runs,
};

pub async fn report(app: &App, user: &User, days: i64) -> Res<Value> {
    identity::check_admin(user)?;
    let from = now() - days * DAY;
    let mut out = stats::since(app, from).await?;
    let (online, all) = machines::online(app).await?;
    out["people"] = push::people_here(app).await?.into();
    out["machines"] = json!({"online": online, "all": all});
    out["runs"] = runs::outcomes(app, from).await?.into();
    out["speech"] = super::speech::chosen(app).await?;
    out["lines"] = identity::lines(app).await?.into();
    out["motion"] = identity::motion(app).await?.into();
    Ok(out)
}
