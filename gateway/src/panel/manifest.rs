//! What a component says about itself: its contents, and what it needs. Its code is never run here, so everything the gateway
//! has to know about contents is written in this file and checked by it.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::platform::{Fail, Res};

pub const MAX_CODE: usize = 2 << 20;
const MAX_BODY: usize = 100_000;
const PERMISSIONS: [&str; 4] = ["members", "images", "remind", "say"];
/// Pictures a component can have, the same for its icon and inside it.
pub const ICONS: &str = include_str!("../../components/icons.json");

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub name: String,
    pub icon: String,
    /// The hue of its icon, 0 to 359.
    pub color: i32,
    pub about: String,
    /// Raised when stored contents have to be converted.
    pub format: i64,
    pub collections: BTreeMap<String, Collection>,
    pub permissions: BTreeSet<String>,
    /// Sites it may read from.
    pub hosts: BTreeSet<String>,
    /// The line under its name: the first counts that are not 0.
    pub summary: Vec<Count>,
    /// What the line says when all counts are 0.
    pub empty: String,
    /// What it shows on the desk without being opened; without one it is an icon there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    /// Made-up contents for a preview.
    pub sample: BTreeMap<String, Vec<Map<String, Value>>>,
    pub license: String,
    /// What is new in this version.
    pub news: String,
    /// Drawn by fan itself, because it shows things no component may read.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub native: bool,
}

/// Drawn by fan from the contents, so no code runs for it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub style: Look,
    pub collection: String,
    /// `number`: the field that is added up, without one the items are counted. `image`: the field with the picture.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub field: String,
    /// `list`: items like any of these are finished and not shown; ticking one off writes the first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub done: Vec<Map<String, Value>>,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    Number,
    #[default]
    List,
    Image,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Collection {
    /// What one of them is called.
    pub name: String,
    pub about: String,
    /// The field that names an item in a list.
    pub title: String,
    #[serde(deserialize_with = "in_order")]
    pub fields: BTreeMap<String, Field>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remind: Option<Remind>,
    /// Its items are the tasks of the chat.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tasks: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Field {
    #[serde(rename = "type")]
    pub kind: Kind,
    pub name: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub default: Value,
    /// Behind a number.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    /// Its place in forms: as they were written, which neither the map nor the database keeps.
    pub pos: u16,
    /// Not in the form a person fills in.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Text,
    /// Several lines.
    Long,
    Number,
    Bool,
    /// 2026-01-31
    Date,
    /// A moment in milliseconds; also taken as text with a time zone.
    Moment,
    Choice,
    /// The id of a person or Bot in the chat.
    Member,
    /// The id of a picture in the chat.
    Image,
    /// Several of them.
    Images,
    /// Several short texts.
    Texts,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Remind {
    /// A field with a moment.
    pub at: String,
    /// A field with a member; without one everybody is told.
    pub who: Option<String>,
    /// Not any more once the item is like this.
    pub unless: Map<String, Value>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Count {
    pub collection: String,
    #[serde(rename = "where")]
    pub with: Map<String, Value>,
    /// "{n} 项没做"
    pub text: String,
}

fn in_order<'de, D: serde::Deserializer<'de>>(from: D) -> Result<BTreeMap<String, Field>, D::Error> {
    struct Fields;
    impl<'de> serde::de::Visitor<'de> for Fields {
        type Value = BTreeMap<String, Field>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("the fields by their names")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let (mut out, mut n) = (BTreeMap::new(), 0);
            while let Some((name, mut field)) = map.next_entry::<String, Field>()? {
                n += 1;
                field.pos = if field.pos == 0 { n } else { field.pos };
                out.insert(name, field);
            }
            Ok(out)
        }
    }
    from.deserialize_map(Fields)
}

fn wrong(why: impl std::fmt::Display) -> Fail {
    Fail::new(422, "bad_component", format!("插件的说明不对：{why}"))
}
fn name_of(text: &str) -> bool {
    (1..=40).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && !text.starts_with('_')
}
static NAMES: std::sync::LazyLock<BTreeSet<String>> =
    std::sync::LazyLock::new(|| serde_json::from_str::<BTreeMap<String, Value>>(ICONS).unwrap_or_default().into_keys().collect());
pub fn known_icon(name: &str) -> bool {
    NAMES.contains(name)
}
pub fn icon_names() -> Vec<&'static str> {
    NAMES.iter().map(String::as_str).collect()
}

impl Manifest {
    /// As somebody would write it: the fields in their order instead of with their places.
    pub fn written(&self) -> String {
        let mut out = json!(self);
        for collection in out["collections"].as_object_mut().into_iter().flat_map(Map::values_mut) {
            let mut fields: Vec<(String, Value)> = collection["fields"].as_object().cloned().unwrap_or_default().into_iter().collect();
            fields.sort_by_key(|(_, f)| f["pos"].as_i64());
            fields.iter_mut().filter_map(|(_, f)| f.as_object_mut()).for_each(|f| drop(f.remove("pos")));
            collection["fields"] = Value::Object(fields.into_iter().collect());
        }
        serde_json::to_string_pretty(&out).unwrap_or_default()
    }

    /// What somebody else wrote. The own ones are checked by a test.
    pub fn check(mut self) -> Res<Self> {
        self.native = false;
        self.name = self.name.split_whitespace().collect::<Vec<_>>().join(" ");
        self.color = self.color.rem_euclid(360);
        self.format = self.format.max(1);
        if self.name.is_empty() || self.name.chars().count() > 20 {
            return Err(wrong("名称要有 1 到 20 个字"));
        }
        if !known_icon(&self.icon) {
            return Err(wrong(format!("没有“{}”这个图标", self.icon)));
        }
        let long = |text: &str, most: usize| text.chars().count() > most;
        if long(&self.about, 500) || long(&self.news, 500) || long(&self.license, 100) || long(&self.empty, 40) {
            return Err(wrong("介绍过长"));
        }
        if let Some(unknown) = self.permissions.iter().find(|p| !PERMISSIONS.contains(&p.as_str())) {
            return Err(wrong(format!("没有“{unknown}”这种权限")));
        }
        for host in &self.hosts {
            let plain = host.len() <= 100
                && host.contains('.')
                && host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-');
            if !plain || host.ends_with('.') || self.hosts.len() > 5 {
                return Err(wrong(format!("网址只写域名，最多 5 个：{host}")));
            }
        }
        if self.collections.is_empty() || self.collections.len() > 20 {
            return Err(wrong("内容要有 1 到 20 种"));
        }
        for (id, c) in &self.collections {
            c.check(id)?;
        }
        if self.summary.len() > 5 || self.summary.iter().any(|s| !self.collections.contains_key(&s.collection) || long(&s.text, 40)) {
            return Err(wrong("summary 写错了"));
        }
        if let Some(card) = &self.card {
            let of = self.collections.get(&card.collection).ok_or_else(|| wrong("card.collection 要写一种内容的名字"))?;
            let kind = of.fields.get(&card.field).map(|f| f.kind);
            let right = match card.style {
                Look::Number => card.field.is_empty() || kind == Some(Kind::Number),
                Look::List => {
                    card.done.len() <= 5 && card.done.iter().all(|d| !d.is_empty() && d.keys().all(|k| of.fields.contains_key(k)))
                }
                Look::Image => matches!(kind, Some(Kind::Image | Kind::Images)),
            };
            if !right {
                return Err(wrong("card 写错了：number 的 field 是数字字段，image 的 field 是图片字段，list 的 done 写已有的字段"));
            }
        }
        for (id, items) in &self.sample {
            let c = self.collections.get(id).ok_or_else(|| wrong(format!("sample 里没有“{id}”这种内容")))?;
            for item in items.iter().take(100) {
                c.merge(None, item.clone(), false).map_err(|f| wrong(format!("sample.{id}：{}", f.message)))?;
            }
        }
        Ok(self)
    }
}

impl Collection {
    fn check(&self, id: &str) -> Res<()> {
        if !name_of(id) || self.fields.is_empty() || self.fields.len() > 40 {
            return Err(wrong(format!("“{id}”的名字只能用字母和数字，字段要有 1 到 40 个")));
        }
        if let Some((name, _)) = self.fields.iter().find(|(name, f)| !name_of(name) || (f.kind == Kind::Choice && f.choices.is_empty())) {
            return Err(wrong(format!("{id}.{name} 写错了")));
        }
        let is = |name: &str, kind: Kind| self.fields.get(name).is_some_and(|f| f.kind == kind);
        if !self.fields.get(&self.title).is_some_and(|f| matches!(f.kind, Kind::Text | Kind::Long)) {
            return Err(wrong(format!("{id}.title 要写成一个文字字段的名字")));
        }
        if self.remind.as_ref().is_some_and(|r| !is(&r.at, Kind::Moment) || r.who.as_ref().is_some_and(|w| !is(w, Kind::Member))) {
            return Err(wrong(format!("{id}.remind 要写一个 moment 字段和一个 member 字段")));
        }
        Ok(())
    }

    /// New fields laid over the old ones. `loose` drops what is wrong instead of refusing it, for contents that are converted.
    pub fn merge(&self, old: Option<&Map<String, Value>>, new: Map<String, Value>, loose: bool) -> Res<Map<String, Value>> {
        let mut out = old.cloned().unwrap_or_default();
        for (name, value) in new {
            if name.starts_with('_') || name == "id" {
                continue; // what fan itself writes beside the fields
            }
            if value.is_null() {
                out.remove(&name);
                continue;
            }
            match (self.fields.get(&name).map(|f| f.take(value.clone())), name.as_str()) {
                (Some(Ok(value)), _) => drop(out.insert(name, value)),
                (None, "order") if value.is_number() => drop(out.insert(name, value)),
                _ if loose => {}
                (Some(Err(why)), _) => return Err(Fail::new(422, "bad_item", format!("{name} {why}"))),
                (None, _) => return Err(Fail::new(422, "bad_item", format!("没有 {name} 这个字段"))),
            }
        }
        for (name, field) in &self.fields {
            if !field.default.is_null() {
                out.entry(name.clone()).or_insert_with(|| field.default.clone());
            }
            if field.required && !loose && out.get(name).is_none_or(|v| v == "") {
                return Err(Fail::new(422, "bad_item", format!("{} 不能空着", if field.name.is_empty() { name } else { &field.name })));
            }
        }
        if serde_json::to_string(&out)?.len() > MAX_BODY {
            return Err(Fail::new(413, "too_large", "这一项的内容太多"));
        }
        Ok(out)
    }

    pub fn remind_at(&self, body: &Map<String, Value>) -> Option<i64> {
        let remind = self.remind.as_ref()?;
        let over = !remind.unless.is_empty() && remind.unless.iter().all(|(k, v)| body.get(k) == Some(v));
        body.get(&remind.at)?.as_i64().filter(|_| !over)
    }
    pub fn images<'a>(&'a self, body: &'a Map<String, Value>) -> impl Iterator<Item = &'a str> {
        let named = self.fields.iter().filter(|(_, f)| matches!(f.kind, Kind::Image | Kind::Images)).filter_map(|(name, _)| body.get(name));
        named.flat_map(|v| v.as_array().map_or(std::slice::from_ref(v), Vec::as_slice)).filter_map(Value::as_str)
    }
}

/// Text of a moment, with its time zone, in milliseconds.
fn moment(text: &str) -> Option<i64> {
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    let text = text.trim().replacen(' ', "T", 1);
    let full =
        if text.matches(':').count() == 2 && text.len() < 23 && !text.contains("Z") { text.replacen('+', ":00+", 1) } else { text.clone() };
    let at = OffsetDateTime::parse(&text, &Rfc3339).or_else(|_| OffsetDateTime::parse(&full, &Rfc3339)).ok()?;
    i64::try_from(at.unix_timestamp_nanos() / 1_000_000).ok()
}
fn date(text: &str) -> bool {
    let numbers: Vec<u32> = text.split('-').filter_map(|n| n.parse().ok()).collect();
    if text.len() != 10 {
        return false;
    }
    let [y, m, d] = numbers.as_slice() else { return false };
    let (Ok(m), Ok(d)) = (u8::try_from(*m), u8::try_from(*d)) else { return false };
    let Ok(month) = time::Month::try_from(m) else { return false };
    time::Date::from_calendar_date(*y as i32, month, d).is_ok()
}

impl Field {
    fn take(&self, value: Value) -> Result<Value, String> {
        let text = value.as_str();
        let right = match self.kind {
            Kind::Text => text.is_some_and(|t| t.chars().count() <= 2000),
            Kind::Long => text.is_some_and(|t| t.chars().count() <= 20_000),
            Kind::Number => value.is_number(),
            Kind::Bool => value.is_boolean(),
            Kind::Date => text.is_some_and(date),
            Kind::Moment => {
                return value
                    .as_i64()
                    .or_else(|| moment(text?))
                    .map(|at| json!(at))
                    .ok_or_else(|| "要写成带时区的时间，如 2026-01-31T09:00:00+08:00".into());
            }
            Kind::Choice => {
                // A Bot may well write the name it saw.
                let found = self.choices.iter().find(|c| text == Some(&c.id) || text == Some(&c.name));
                let known = || self.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>().join("、");
                return found.map(|c| json!(c.id)).ok_or_else(|| format!("只能是 {}", known()));
            }
            Kind::Member | Kind::Image => text.is_some_and(|t| (3..=60).contains(&t.len())),
            Kind::Images => value.as_array().is_some_and(|l| l.len() <= 20 && l.iter().all(|t| t.as_str().is_some_and(|t| t.len() <= 60))),
            Kind::Texts => {
                value.as_array().is_some_and(|l| l.len() <= 200 && l.iter().all(|t| t.as_str().is_some_and(|t| t.chars().count() <= 500)))
            }
        };
        let kind = match self.kind {
            Kind::Date => "要写成 2026-01-31",
            Kind::Number => "要写数字",
            Kind::Bool => "要写 true 或 false",
            Kind::Member | Kind::Image => "要写编号",
            Kind::Images => "要写一组编号",
            Kind::Texts => "要写一组短文字",
            _ => "要写文字，而且不能太长",
        };
        if right { Ok(value) } else { Err(kind.into()) }
    }
}

/// Tags that could open a page of their own, where none of the locks below holds.
const REFUSED: [&str; 9] = ["<iframe", "<frame", "<object", "<embed", "<portal", "<fencedframe", "<link", "<base", "<meta"];

pub fn check_code(html: &str) -> Res<()> {
    if html.trim().is_empty() || html.len() > MAX_CODE {
        return Err(Fail::new(413, "too_large", "插件的代码要在 2 MB 以内，不能是空的"));
    }
    let lower = html.to_ascii_lowercase();
    match REFUSED.iter().find(|tag| lower.contains(*tag)) {
        Some(tag) => Err(wrong(format!("代码里不能有 {tag}"))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_are_checked_field_by_field() {
        let c: Collection = serde_json::from_value(json!({"title": "text", "fields": {
            "text": {"type": "text", "required": true}, "done": {"type": "bool", "default": false}, "at": {"type": "moment"},
            "kind": {"type": "choice", "choices": [{"id": "a", "name": "甲"}]}, "day": {"type": "date"}
        }}))
        .unwrap();
        let object = |v: Value| v.as_object().unwrap().clone();
        let made =
            c.merge(None, object(json!({"text": "买菜", "kind": "甲", "at": "2026-01-01T08:00:00+08:00", "_by": "x"})), false).unwrap();
        assert_eq!(Value::Object(made.clone()), json!({"text": "买菜", "done": false, "kind": "a", "at": 1_767_225_600_000_i64}));
        let later = c.merge(Some(&made), object(json!({"done": true, "at": null})), false).unwrap();
        assert!(later["done"] == true && !later.contains_key("at") && later["text"] == "买菜");
        for bad in [
            json!({"text": ""}),
            json!({"text": "x", "nope": 1}),
            json!({"text": "x", "day": "2026-13-01"}),
            json!({"text": "x", "day": "2026-02-31"}),
            json!({"text": 5}),
            json!({"text": "x", "at": "明天"}),
        ] {
            assert!(c.merge(None, object(bad.clone()), false).is_err(), "{bad}");
        }
        assert_eq!(moment("2026-01-01T08:00+08:00"), Some(1_767_225_600_000));
    }
    #[test]
    fn fields_keep_the_order_they_were_written_in() {
        let c: Collection = serde_json::from_str(r#"{"title": "z", "fields": {"z": {"type": "text"}, "a": {"type": "bool"}}}"#).unwrap();
        assert!(c.fields["z"].pos < c.fields["a"].pos);
        let kept: Collection = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert!(kept.fields["z"].pos < kept.fields["a"].pos);
    }
    #[test]
    fn code_cannot_open_pages() {
        assert!(check_code("<b>hi</b>").is_ok());
        assert!(check_code("<IFRAME src=x>").is_err());
    }
}
