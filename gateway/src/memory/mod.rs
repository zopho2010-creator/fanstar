//! What is worth keeping for a Bot, alone with its owner or in one group. Who may see and change it is decided by `collab`.
mod mask;
mod store;

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::platform::{Conn, Fail, Res, Tx, not_found, sha256_hex};

pub use store::{Memory, imports};

pub const MAX_TEXT: usize = 8000;
pub const MAX_OWNED: i64 = 5000;
/// With one round go at most so many that fit, and so much text; what always goes along leaves some room for them.
const MOST: usize = 4;
const CHARS: usize = 3000;
const CHARS_ALWAYS: usize = 2200;
const MOST_ALWAYS: i64 = 40;
/// More words of a long message do not find anything better.
const MAX_WORDS: usize = 120;
const PAGE: i64 = 50;
/// So many are looked at for those that really fit.
const CANDIDATES: i64 = 60;
/// A word in more of them than this, and in more than one of twenty, says nothing about any one of them.
const COMMON: i64 = 8;

/// `bot`: of one Bot; `member`: of one Bot in one group (`group/Bot`). `user` and `intro` are only proposals, for what all Bots of
/// somebody shall know and for what a group is for.
pub const SCOPES: [&str; 4] = ["bot", "member", "user", "intro"];

pub struct New<'a> {
    /// One of `SCOPES`, and which.
    pub scope: &'a str,
    pub place_id: &'a str,
    pub owner_id: &'a str,
    pub always: bool,
    /// Its owner has to agree first.
    pub pending: bool,
    pub by: (&'a str, &'a str),
    pub source: Value,
}
pub struct Saved {
    pub id: String,
    /// It was there already.
    pub known: bool,
    pub masked: bool,
}
#[derive(Debug, Default)]
pub struct Filter<'a> {
    pub scope: Option<&'a str>,
    pub place_id: Option<&'a str>,
    pub find: &'a str,
    pub pending: bool,
    pub skip: i64,
}
pub enum Want<'a> {
    /// What always goes along and what fits these words, without what this run has already.
    Round {
        words: &'a [String],
        not: &'a [String],
    },
    Words(&'a [String]),
    All {
        skip: i64,
    },
}

/// The text as it is stored, its fingerprint, and whether something in it was covered.
fn tidy(text: &str) -> Res<(String, String, bool)> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Fail::new(400, "empty", "内容不能为空"));
    }
    if text.chars().count() > MAX_TEXT {
        return Err(Fail::new(400, "too_long", format!("一条记忆最多 {MAX_TEXT} 字")));
    }
    let kept = mask::mask(text);
    let hash = sha256_hex(&kept.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" "));
    let masked = kept != text;
    Ok((kept, hash, masked))
}

/// Without passwords and keys.
pub fn covered(text: &str) -> String {
    mask::mask(text)
}

/// The owner is locked by the caller, and the chat if it belongs to one. The same content is not stored twice.
pub async fn save(tx: &mut Tx, new: &New<'_>, text: &str) -> Res<Saved> {
    let (text, hash, masked) = tidy(text)?;
    if let Some(old) = store::same(tx, new.scope, new.place_id, &hash).await? {
        let always = old.always || new.always;
        let pending = old.pending && new.pending;
        if (always, pending) != (old.always, old.pending) {
            store::set(tx, &old, always, pending).await?;
        }
        return Ok(Saved { id: old.id, known: true, masked });
    }
    if new.by.0 == "bot" && store::was_deleted(tx, new.scope, new.place_id, &hash).await? {
        return Err(Fail::new(409, "forgotten", "对方删过这一条，不要再记"));
    }
    if store::owned(tx, new.owner_id).await? >= MAX_OWNED {
        return Err(Fail::new(409, "too_many", format!("记忆已达 {MAX_OWNED} 条上限，请先删除部分内容")));
    }
    Ok(Saved { id: store::add(tx, new, &text, &hash).await?, known: false, masked })
}
/// Returns whether something was covered.
pub async fn set_text(tx: &mut Tx, memory: &Memory, text: &str) -> Res<bool> {
    let (text, hash, masked) = tidy(text)?;
    if text != memory.text {
        free(tx, memory, &hash).await?;
        store::set_text(tx, memory, &text, &hash).await?;
    }
    Ok(masked)
}
async fn free(tx: &mut Tx, memory: &Memory, hash: &str) -> Res<()> {
    match store::same(tx, &memory.scope, &memory.place_id, hash).await? {
        Some(other) if other.id != memory.id => Err(Fail::new(409, "known", "已有相同内容")),
        _ => Ok(()),
    }
}
pub async fn set_always(tx: &mut Tx, memory: &Memory, always: bool) -> Res<()> {
    store::set(tx, memory, always, memory.pending).await
}
/// `for_good`: somebody does not want it, so no Bot writes the same down again.
pub async fn delete(tx: &mut Tx, memory: &Memory, for_good: bool) -> Res<()> {
    store::delete(tx, memory, for_good).await
}
/// An account is deleted, or one of its Bots: what was kept for it goes.
pub async fn forget(tx: &mut Tx, owner_id: &str, bot_id: Option<&str>) -> Res<()> {
    for memory in store::of_owner(tx, owner_id, bot_id).await? {
        store::delete(tx, &memory, false).await?;
    }
    if bot_id.is_none() {
        imports::forget(tx, owner_id).await?;
    }
    Ok(())
}
/// A group is deleted, and with it what its Bots knew of it. `locked`: those who are told so.
pub async fn clear(tx: &mut Tx, chat_id: &str, locked: &[String]) -> Res<()> {
    store::clear(tx, chat_id, locked).await
}
/// How many proposals wait for one text.
pub async fn waiting(conn: &mut Conn, scope: &str, place_id: &str) -> Res<i64> {
    store::waiting(conn, scope, place_id).await
}

pub async fn get(conn: &mut Conn, id: &str) -> Res<Memory> {
    store::get(conn, id).await?.ok_or_else(not_found)
}
pub async fn row(conn: &mut Conn, id: &str) -> Res<Value> {
    store::row(conn, id).await?.ok_or_else(not_found)
}
pub async fn counts(conn: &mut Conn, owner_id: &str) -> Res<Vec<Value>> {
    store::counts(conn, owner_id).await
}
/// One page of them, and whether there are more.
pub async fn list(conn: &mut Conn, owner_id: &str, filter: &Filter<'_>) -> Res<(Vec<Value>, bool)> {
    let mut rows = store::list(conn, owner_id, filter, PAGE + 1).await?;
    let more = rows.len() as i64 > PAGE;
    rows.truncate(PAGE as usize);
    Ok((rows, more))
}
pub async fn user_news(conn: &mut Conn, user_id: &str, since: i64) -> Res<Option<Value>> {
    store::user_news(conn, user_id, since).await
}

// ---- for a Bot. `places` are written `scope:id`.

/// What goes along with one round, cut to the limit.
pub async fn for_round(conn: &mut Conn, places: &[String], text: &str, not: &[String]) -> Res<Vec<Memory>> {
    let said = Said::read(text);
    let words = said.words();
    let found = store::fitting(conn, places, &Want::Round { words: &words, not }, MOST_ALWAYS + CANDIDATES).await?;
    let (all, spread) = store::spread(conn, places, &words).await?;
    let (mut left, mut always, mut fitting) = (CHARS, CHARS_ALWAYS, MOST);
    let mut out = Vec::new();
    for mut memory in said.fit(found, all, &spread) {
        let constant = memory.always;
        let room = if constant { always.min(left) } else { left };
        if !constant && fitting == 0 {
            break;
        }
        let size = memory.text.chars().count();
        if size > room {
            // The beginning of a long one still says what it is about; a few words of it would not.
            if room < 200 {
                continue;
            }
            memory.text = memory.text.chars().take(room - 2).chain("……".chars()).collect();
        }
        let size = size.min(room);
        left -= size;
        if constant {
            always -= size;
        } else {
            fitting -= 1;
        }
        out.push(memory);
    }
    Ok(out)
}
pub async fn find(conn: &mut Conn, places: &[String], text: &str) -> Res<Vec<Memory>> {
    let mut words = words(text);
    if words.is_empty() {
        words.push(text.trim().to_lowercase());
    }
    store::fitting(conn, places, &Want::Words(&words), 20).await
}
pub async fn all(conn: &mut Conn, places: &[String], skip: i64) -> Res<Vec<Memory>> {
    store::fitting(conn, places, &Want::All { skip: skip.max(0) }, PAGE).await
}

pub async fn used(tx: &mut Tx, chat_id: &str, run_id: &str, ids: &[String]) -> Res<()> {
    if ids.is_empty() { Ok(()) } else { store::used(tx, chat_id, run_id, ids).await }
}
/// What these runs were given and what still reads the same.
pub async fn given(conn: &mut Conn, runs: &[String]) -> Res<Vec<String>> {
    store::given(conn, runs).await
}
pub async fn wrote(tx: &mut Tx, chat_id: &str, run_id: &str, id: &str, instead: bool) -> Res<()> {
    store::wrote(tx, chat_id, run_id, id, instead).await
}
pub async fn took_back(tx: &mut Tx, chat_id: &str, run_id: &str, id: &str) -> Res<()> {
    store::took_back(tx, chat_id, run_id, id).await
}
pub async fn of_run(conn: &mut Conn, run_id: &str, owner_id: &str, saved: bool) -> Res<Vec<Value>> {
    store::of_run(conn, run_id, owner_id, saved).await
}
pub async fn uses(conn: &mut Conn, chat_id: &str, since: i64, runs: Option<&[String]>) -> Res<Vec<Value>> {
    store::uses(conn, chat_id, since, runs).await
}

// ---- words

/// Characters that only hold a sentence together, and those that say nothing when two of them meet.
const EMPTY: &str = "的了吗呢吧啊呀哦嗯么是和与或就都也还很太把被给让它们您咱这那谁什怎些";
const WEAK: &str = "在有要会能可以对从到为我你他她哪几个一不没请帮下上里中看说做用想来去再又";
const EMPTY_WORDS: [&str; 24] = [
    "the", "and", "for", "are", "was", "you", "your", "with", "that", "this", "have", "has", "from", "what", "how", "why", "can", "not",
    "but", "all", "please", "will", "would", "should",
];

/// Pairs that stand in texts about anything. They bring nothing along by themselves; whoever searches for one still finds it.
const ANYWHERE: [&str; 113] = [
    "一次", "两次", "三次", "每次", "这次", "上次", "下次", "再次", "次数", "另外", "同时", "现在", "目前", "之前", "之后", "以前", "以后",
    "刚刚", "今天", "昨天", "明天", "时候", "时间", "一直", "已经", "还是", "但是", "如果", "因为", "所以", "或者", "虽然", "不过", "其实",
    "应该", "可能", "必须", "需要", "可以", "不能", "没有", "不是", "就是", "只是", "还有", "只有", "知道", "觉得", "感觉", "直接", "自动",
    "默认", "正常", "异常", "突然", "提示", "情况", "东西", "地方", "方案", "办法", "功能", "项目", "任务", "实现", "支持", "使用", "进行",
    "增加", "处理", "检查", "确认", "退出", "返回", "恢复", "重新", "继续", "开始", "结束", "完成", "失败", "成功", "触发", "发送", "显示",
    "打开", "关闭", "保留", "保存", "修改", "更新", "固定", "注意", "无关", "相关", "问题", "原因", "结果", "内容", "状态", "信息", "数据",
    "文件", "目录", "系统", "用户", "全部", "所有", "版本", "单独", "实际", "最后", "每个",
];
const ANYWHERE_WORDS: [&str; 32] = [
    "user", "users", "file", "files", "path", "dir", "app", "data", "code", "test", "tests", "run", "runs", "bug", "bugs", "fix", "error",
    "log", "logs", "info", "warn", "true", "false", "null", "none", "mode", "type", "name", "list", "text", "line", "time",
];

/// Whether two neighbours in Chinese say what a text is about.
fn telling(pair: &[char]) -> bool {
    let empty = pair.iter().any(|c| EMPTY.contains(*c)) || pair.iter().all(|c| WEAK.contains(*c));
    !empty && !ANYWHERE.contains(&&*pair.iter().collect::<String>())
}
/// What somebody said, as far as it can call something to mind without being asked to.
struct Said {
    letters: Vec<String>,
    chinese: Vec<Vec<char>>,
}
impl Said {
    fn read(text: &str) -> Self {
        let (mut letters, mut chinese) = (Vec::new(), Vec::new());
        for run in runs(text) {
            if is_han(run[0]) {
                if chinese.len() < MAX_WORDS && run.windows(2).any(telling) && !chinese.contains(&run) {
                    chinese.push(run);
                }
            } else {
                let word: String = run.into_iter().collect();
                if letters.len() < MAX_WORDS && is_word(&word) && !ANYWHERE_WORDS.contains(&&*word) && !letters.contains(&word) {
                    letters.push(word);
                }
            }
        }
        Self { letters, chinese }
    }
    fn words(&self) -> Vec<String> {
        let pairs = self.chinese.iter().flat_map(|run| run.windows(2).filter(|p| telling(p)).map(|p| p.iter().collect()));
        let mut seen = HashSet::new();
        self.letters.iter().cloned().chain(pairs).filter(|w| seen.insert(w.clone())).take(MAX_WORDS).collect()
    }
    /// How well a text fits, if it is about the same. `spread`: in how many of `all` each word is.
    fn fits(&self, text: &str, all: i64, spread: &HashMap<String, i64>) -> Option<f64> {
        let text = text.to_lowercase();
        let own: HashSet<String> = runs(&text).filter(|run| !is_han(run[0])).map(|run| run.into_iter().collect()).collect();
        // What both say, each once: how rare it is, and whether it is more than any two characters.
        let mut hits: HashMap<String, (i64, bool)> = HashMap::new();
        for word in self.letters.iter().filter(|w| own.contains(*w)) {
            let special = word.len() >= 4 || is_name(word);
            hits.insert(word.clone(), (spread.get(word).copied().unwrap_or(1), special));
        }
        for run in &self.chinese {
            let has = |from: usize, to: usize| to <= run.len() && text.contains(&run[from..to].iter().collect::<String>());
            let mut from = 0;
            while from + 2 <= run.len() {
                let mut to = from + 1;
                while has(from, to + 1) {
                    to += 1;
                }
                let pairs: Vec<String> = run[from..to].windows(2).filter(|p| telling(p)).map(|p| p.iter().collect()).collect();
                if let Some(rarest) = pairs.iter().map(|p| spread.get(p).copied().unwrap_or(1)).min() {
                    hits.insert(run[from..to].iter().collect(), (rarest, pairs.len() >= 2));
                }
                from = to;
            }
        }
        let rare = |n: i64| n <= COMMON.max(all / 20);
        // The more was said, the more of it is somewhere else by chance.
        let topics = self.letters.len() + self.chinese.len();
        let enough = hits.len() >= 2 + topics / 12 && hits.values().any(|(n, _)| rare(*n))
            || topics <= 12 && hits.values().any(|(n, special)| *special && rare(*n))
            || topics <= 3 && text.chars().count() <= 120 && hits.values().any(|(n, _)| rare(*n));
        let worth: f64 = hits.values().map(|(n, _)| (1.0 + all as f64 / (*n).max(1) as f64).ln() + 0.5).sum();
        enough.then(|| worth / (1.0 + text.chars().count() as f64 / 200.0))
    }
    /// What always goes along, then what fits, best first.
    fn fit(&self, found: Vec<Memory>, all: i64, spread: &HashMap<String, i64>) -> Vec<Memory> {
        let (mut out, rest): (Vec<Memory>, Vec<Memory>) = found.into_iter().partition(|m| m.always);
        let mut fitting: Vec<_> = rest.into_iter().filter_map(|m| Some((self.fits(&m.text, all, spread)?, m))).collect();
        fitting.sort_by(|(a, _), (b, _)| b.total_cmp(a)); // of equals the newest is first already
        out.extend(fitting.into_iter().map(|(_, m)| m));
        out
    }
}

fn is_han(c: char) -> bool {
    ('\u{3400}'..='\u{9fff}').contains(&c)
}
/// Letters and digits without a break, or Chinese without a break.
fn runs(text: &str) -> impl Iterator<Item = Vec<char>> {
    let lower = text.to_lowercase();
    let pieces: Vec<Vec<char>> = lower.split(|c: char| !c.is_alphanumeric() && c != '_').map(|p| p.chars().collect()).collect();
    pieces.into_iter().flat_map(|p| p.chunk_by(|a, b| is_han(*a) == is_han(*b)).map(<[char]>::to_vec).collect::<Vec<_>>())
}
/// Letters and digits together are a name of something, such as `s3`.
fn is_name(word: &str) -> bool {
    word.contains(|c: char| c.is_ascii_digit()) && word.contains(char::is_alphabetic)
}
fn is_word(word: &str) -> bool {
    let size = word.chars().count();
    (size >= 3 || size == 2 && is_name(word)) && !EMPTY_WORDS.contains(&word)
}

/// What to look for: words of letters and digits, and pairs of neighbours in Chinese, which has no spaces.
fn words(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut add = |word: String| {
        if out.len() < MAX_WORDS && seen.insert(word.clone()) {
            out.push(word);
        }
    };
    for run in runs(text) {
        if is_han(run[0]) {
            for pair in run.windows(2).filter(|p| !p.iter().any(|c| EMPTY.contains(*c)) && !p.iter().all(|c| WEAK.contains(*c))) {
                add(pair.iter().collect());
            }
        } else {
            let word: String = run.iter().collect();
            if is_word(&word) {
                add(word);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_mean_something() {
        assert_eq!(words("这次的部署用 Docker 吗？端口是 8811"), ["部署", "署用", "docker", "端口", "8811"]);
        assert!(words("你能帮我看一下吗").is_empty() && words("Can you do the ok").is_empty());
        assert_eq!(words(&"部署".repeat(500)).len(), 2);
    }

    #[test]
    fn a_text_is_known_by_what_it_says() {
        let hash = |text: &str| tidy(text).unwrap().1;
        assert_eq!(hash(" 用  Rust \n"), hash("用 rust"));
        assert_ne!(hash("用 rust"), hash("用 go"));
        assert!(tidy("  ").is_err() && tidy(&"字".repeat(8001)).is_err() && tidy("密码：hunter2").unwrap().2);
    }

    #[test]
    fn only_what_is_about_the_same_comes_along() {
        let memory = |id: &str, text: &str| Memory {
            id: id.into(),
            scope: "bot".into(),
            place_id: "b_1".into(),
            owner_id: "u_1".into(),
            text: text.into(),
            always: id == "rule",
            pending: false,
            by_kind: "user".into(),
            by_id: "u_1".into(),
            updated_at: 1000,
        };
        let long = "温室的控制器 GH-7（地址 0x2a4）每 15 秒触发一次采样，异常退出的原因是电源：同一时间只能打开一路，所以另外两路要保留 200 毫秒。\
                    用户的 app 目录固定在 D:\\greenhouse，注意里面有无关的旧文件，重新编译之前先退出采集程序，结束以后数据会自动保存。";
        let all = [
            memory("rule", "清单用中文写"),
            memory("long", long),
            memory("peanut", "花生酱要写进清单"),
            memory("walnut", "核桃也不能吃"),
            memory("deploy", "Deploying needs a yes from its owner"),
        ];
        let ids = |text: &str, all_there_are: i64, spread: &[(&str, i64)]| {
            let spread = spread.iter().map(|(w, n)| ((*w).to_owned(), *n)).collect();
            Said::read(text).fit(all.to_vec(), all_there_are, &spread).into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        let few = |text: &str| ids(text, 5, &[]);
        // Words that stand anywhere say nothing.
        assert_eq!(few("为什么你刚刚老是用一个无关紧要的记忆"), ["rule"]);
        assert_eq!(few("附件为什么要添加两次，第一次必定没反应，退出再返回就恢复正常"), ["rule"]);
        assert_eq!(few("把 app 里的 user 目录改一下"), ["rule"]);
        // Parts of words are none.
        assert_eq!(few("house 和 ploy"), ["rule"]);
        assert_eq!(few("还剩下 15 个按钮"), ["rule"]);
        // What is meant is still found, the best first.
        assert_eq!(few("今天买点花生吧"), ["rule", "peanut"]);
        assert_eq!(few("核桃怎么办"), ["rule", "walnut"]);
        assert_eq!(few("温室那边采样怎么不动了"), ["rule", "long"]);
        assert_eq!(few("查一下 0x2a4"), ["rule", "long"]);
        assert_eq!(few("deploying 之前还要问吗"), ["rule", "deploy"]);
        // A word that is in many of them is not what one of them is about.
        assert_eq!(ids("deploying 之前还要问吗", 200, &[("deploying", 30)]), ["rule"]);
        // Whoever searches finds these words as well.
        assert_eq!(words("更新 s3"), ["更新", "s3"]);
    }
}
