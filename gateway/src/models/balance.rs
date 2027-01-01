//! How much is left. There is no common way to ask, so the known ones are tried, and one that worked is remembered.
use serde_json::Value;

use super::{Access, Balance, BalanceFrom, Trouble};
use crate::platform::{Fail, Res, now};

/// From this on it is only a way to say "no limit".
const ENDLESS: f64 = 1e8;
type Left = (Option<f64>, String);

/// `a.0.b`: the names and numbers that lead to a value.
fn at<'a>(value: &'a Value, field: &str) -> Option<&'a Value> {
    value.pointer(&format!("/{}", field.replace('.', "/")))
}
fn number(value: &Value, field: &str) -> Option<f64> {
    let value = at(value, field)?;
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()).filter(|n| n.is_finite())
}

pub fn check(from: &BalanceFrom) -> Res<()> {
    let field_ok = !from.field.is_empty()
        && from.field.len() <= 200
        && !from.field.starts_with('/')
        && !from.field.ends_with('/')
        && !from.field.contains("..");
    let ok =
        from.path.starts_with('/') && !from.path.starts_with("//") && from.path.len() <= 300 && field_ok && from.unit.chars().count() <= 10;
    if ok { Ok(()) } else { Err(Fail::new(422, "bad_balance", "余额的地址要以 / 开头，并写明数字在哪个字段")) }
}

/// The known ways: where to look, and how to read what comes. `/v1` stands for the API's own address.
const WAYS: [&str; 4] = ["/user/balance", "/v1/usage", "/v1/dashboard/billing/subscription", "/api/v1/credits"];

async fn one(access: &Access, way: &str) -> Result<Option<Left>, Trouble> {
    let own =
        access.base_url.split("://").nth(1).and_then(|rest| rest.split_once('/')).map_or(String::new(), |(_, path)| format!("/{path}"));
    let path = match way.strip_prefix("/v1") {
        Some(rest) => format!("{own}{rest}"),
        None => way.to_owned(),
    };
    let Some(v) = access.get(&path).await? else { return Ok(None) };
    let text = |field: &str| at(&v, field).and_then(Value::as_str).unwrap_or_default().to_owned();
    Ok(match way {
        "/user/balance" => number(&v, "balance_infos.0.total_balance").map(|n| (Some(n), text("balance_infos.0.currency"))),
        "/v1/usage" => {
            let left = number(&v, "remaining").or(number(&v, "balance"));
            left.map(|n| (Some(n).filter(|n| *n >= 0.0), text("unit")))
        }
        "/api/v1/credits" => {
            number(&v, "data.total_credits").zip(number(&v, "data.total_usage")).map(|(all, used)| (Some(all - used), "USD".into()))
        }
        _ => {
            let Some(limit) = number(&v, "hard_limit_usd") else { return Ok(None) };
            if limit >= ENDLESS {
                return Ok(Some((None, String::new())));
            }
            let used = access.get(&path.replace("subscription", "usage")).await?.as_ref().and_then(|u| number(u, "total_usage"));
            used.map(|cents| (Some(limit - cents / 100.0), "USD".into()))
        }
    })
}

pub async fn read(access: &Access, from: Option<&BalanceFrom>, last: Option<&str>) -> Result<Balance, Trouble> {
    let none = |detail: String| Trouble::new("no_balance", detail);
    let ((left, unit), way) = if let Some(from) = from {
        let value = access.get(&from.path).await?.unwrap_or_default();
        let left = number(&value, &from.field).ok_or_else(|| none(value.to_string().chars().take(300).collect()))?;
        ((Some(left), from.unit.clone()), from.path.clone())
    } else {
        let mut found = None;
        let known = last.filter(|w| WAYS.contains(w));
        for way in known.into_iter().chain(WAYS.into_iter().filter(|w| Some(*w) != known)) {
            match one(access, way).await {
                Ok(Some(left)) => {
                    found = Some((left, way.to_owned()));
                    break;
                }
                // Nothing there answers at all: asking for other things does not help.
                Err(t) if matches!(t.reason, "api_unreachable" | "api_blocked" | "bad_address") => return Err(t),
                _ => {}
            }
        }
        found.ok_or_else(|| none(String::new()))?
    };
    Ok(Balance { left, unit, at: now(), way })
}
