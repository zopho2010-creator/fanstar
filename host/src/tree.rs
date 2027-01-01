//! The branches of the repository a Bot works in, as a page draws them: the line of the main folder, what branched off it, and where
//! that came back. In a folder without Git only what lies in it.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use fan_protocol::{Made, Worktree};
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};

use crate::{
    files,
    git::{self, fail, git, head, root},
};

type Res<T> = Result<T, fan_protocol::HostError>;

/// So far back it looks for where something branched off.
const LINE: &str = "2000";
/// So many are drawn beside those that belong to the topic; the others are only named.
const OPEN: usize = 8;
const MERGED: usize = 3;
/// A branch without commits of its own may still be worked on: so many of them are looked at.
const LOOKED: usize = 12;
const NAMED: usize = 200;
/// So many Git processes at the same time.
const AT_ONCE: usize = 6;

/// One commit of the main folder.
struct Commit {
    id: String,
    at: i64,
    title: String,
}
struct Line(Vec<Commit>);

impl Line {
    async fn read(folder: &Path) -> Res<Self> {
        let said = git(folder, &["log", "--first-parent", "-n", LINE, "--format=%H%x00%ct%x00%s", "HEAD"]).await?;
        let commit = |line: &str| {
            let mut words = line.splitn(3, '\0');
            Some(Commit { id: words.next()?.into(), at: words.next()?.parse().ok()?, title: words.next()?.into() })
        };
        Ok(Self(said.lines().filter_map(commit).collect()))
    }
    fn at(&self, id: &str) -> Option<usize> {
        self.0.iter().position(|c| c.id == id)
    }
    /// The oldest commit of the line that holds this one: itself, or what brought it in.
    async fn holding(&self, folder: &Path, id: &str) -> Option<usize> {
        if let Some(at) = self.at(id) {
            return Some(at);
        }
        let holds = async |k: usize| git(folder, &["merge-base", "--is-ancestor", id, &self.0[k].id]).await.is_ok();
        let (mut newer, mut older) = (0, self.0.len());
        if older == 0 || !holds(0).await {
            return None;
        }
        while older - newer > 1 {
            let middle = usize::midpoint(newer, older);
            if holds(middle).await { newer = middle } else { older = middle }
        }
        Some(newer)
    }
}

#[derive(Clone)]
struct Named {
    name: String,
    head: String,
    at: i64,
    /// Where it is checked out, if it is.
    folder: Option<PathBuf>,
    /// All of its commits are in the main folder.
    merged: bool,
}

async fn branches(folder: &Path) -> Res<Vec<Named>> {
    let all = "--format=%(refname:lstrip=2)%00%(objectname)%00%(committerdate:unix)%00%(worktreepath)";
    let merged = git(folder, &["for-each-ref", "--merged=HEAD", "--format=%(refname:lstrip=2)", "refs/heads"]).await?;
    let merged: HashSet<&str> = merged.lines().collect();
    let said = git(folder, &["for-each-ref", "--sort=-committerdate", all, "refs/heads"]).await?;
    let one = |line: &str| {
        let mut words = line.split('\0');
        let (name, head, at, place) = (words.next()?, words.next()?, words.next()?, words.next()?);
        let folder = Some(PathBuf::from(place)).filter(|p| !place.is_empty() && p.is_dir());
        Some(Named { name: name.into(), head: head.into(), at: at.parse().ok()?, folder, merged: merged.contains(name) })
    };
    Ok(said.lines().filter_map(one).collect())
}

/// Which repository a folder belongs to: the same for all its checkouts.
pub async fn repo(folder: &Path) -> Res<String> {
    let said = git(folder, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?;
    let real = std::fs::canonicalize(&said).map_or_else(|_| PathBuf::from(&said), |p| crate::setup::plain(&p));
    Ok(real.to_string_lossy().into_owned())
}

/// What is in a checkout and not in a commit.
async fn unsaved(folder: &Path) -> usize {
    git(folder, &["status", "--porcelain", "--untracked-files=normal"]).await.map_or(0, |said| said.lines().count())
}

/// Where a branch left the main folder, and what brought it back if something did.
struct Course {
    base: Option<String>,
    from: Option<usize>,
    into: Option<usize>,
}
impl Course {
    async fn of(folder: &Path, line: &Line, branch: &Named) -> Self {
        let base = async |a: &str| git(folder, &["merge-base", a, &branch.head]).await.ok();
        if !branch.merged {
            let base = base("HEAD").await;
            let from = match &base {
                Some(id) => line.holding(folder, id).await,
                None => None,
            };
            return Self { base, from, into: None };
        }
        let into = line.holding(folder, &branch.head).await;
        // It has nothing of its own, or the main folder went on along it: there is no way back to draw.
        let before = into.filter(|k| line.0[*k].id != branch.head).and_then(|k| Some((k, &line.0.get(k + 1)?.id)));
        let Some((into, before)) = before else { return Self { base: Some(branch.head.clone()), from: into, into: None } };
        let base = base(before).await;
        let from = match &base {
            Some(id) => line.holding(folder, id).await,
            None => None,
        };
        Self { base, from, into: Some(into) }
    }
}

struct Drawn {
    named: Named,
    course: Course,
    files: usize,
    ahead: u64,
    unsaved: usize,
}
async fn draw(folder: &Path, line: &Line, named: Named, unsaved: usize) -> Drawn {
    let course = Course::of(folder, line, &named).await;
    let ahead = if named.merged { 0 } else { git::ahead(folder, "HEAD", &named.head).await.unwrap_or(0) };
    let files = match (&course.base, &named.folder) {
        _ if named.merged && unsaved == 0 => 0,
        // With what it has not committed yet.
        (Some(base), Some(there)) => {
            let changed = git(there, &["diff", "--name-only", base]).await.unwrap_or_default();
            let new = git(there, &["ls-files", "--others", "--exclude-standard", ":/"]).await.unwrap_or_default();
            changed.lines().chain(new.lines()).count()
        }
        (Some(base), None) => git(folder, &["diff", "--name-only", base, &named.head]).await.map_or(0, |said| said.lines().count()),
        (None, _) => 0,
    };
    Drawn { named, course, files, ahead, unsaved }
}

/// `own`: the branches this topic has made itself. They are always drawn.
pub async fn tree(folder: &Path, tree: Option<&Worktree>, own: &[String], data: &Path) -> Res<Value> {
    match root(folder).await {
        Err(e) if e.code == "not_git" || e.code == "no_git" => return files::inside_of(folder, data),
        top => top?,
    };
    let (repo, on) = (repo(folder).await?, git(folder, &["branch", "--show-current"]).await?);
    let main = |line: &Line, unsaved: usize| {
        let now = line.0.first();
        json!({"on": on, "commit": now.map(|c| &c.id), "at": now.map(|c| c.at), "unsaved": unsaved})
    };
    if head(folder, "HEAD").await.is_err() {
        let none = Line(vec![]);
        return Ok(
            json!({"git": true, "folder": folder, "repo": repo, "main": main(&none, unsaved(folder).await), "commits": [], "branches": [], "open": [], "merged": []}),
        );
    }
    let (line, all, here) = tokio::join!(Line::read(folder), branches(folder), unsaved(folder));
    let line = line?;
    let is_own = |b: &Named| tree.is_some_and(|t| t.branch == b.name) || own.contains(&b.name);
    let mut looked = 0;
    // Whether anything is left in a checkout decides whether a branch without commits of its own is one that is worked on.
    let all = all?.into_iter().filter(|b| b.name != on).map(|b| {
        let look = b.merged && b.folder.is_some() && (is_own(&b) || looked < LOOKED);
        looked += usize::from(look);
        async move {
            let left = match b.folder.as_deref().filter(|_| look) {
                Some(there) => unsaved(there).await,
                None => 0,
            };
            (b, left)
        }
    });
    let all: Vec<(Named, usize)> = stream::iter(all.collect::<Vec<_>>()).buffered(AT_ONCE).collect().await;
    let (mut open, mut merged) = (0, 0);
    let (mut drawn, mut more_open, mut more_merged) = (vec![], vec![], vec![]);
    for (branch, left) in all {
        let done = branch.merged && left == 0;
        let (count, most, rest) = if done { (&mut merged, MERGED, &mut more_merged) } else { (&mut open, OPEN, &mut more_open) };
        // One that never had anything is no news to anybody but its topic.
        let empty = done && line.at(&branch.head).is_some();
        if is_own(&branch) {
            drawn.push((branch, left));
        } else if *count < most && !empty {
            *count += 1;
            drawn.push((branch, left));
        } else if rest.len() < NAMED {
            rest.push(json!({"name": branch.name, "at": branch.at}));
        }
    }
    let drawing = drawn.into_iter().map(|(named, left)| draw(folder, &line, named, left)).collect::<Vec<_>>();
    let drawn: Vec<Drawn> = stream::iter(drawing).buffered(AT_ONCE).collect().await;
    let mut needed: Vec<usize> = drawn.iter().flat_map(|d| [d.course.from, d.course.into]).flatten().chain([0]).collect();
    needed.sort_unstable();
    needed.dedup();
    let commits: Vec<Value> =
        needed.iter().filter_map(|k| line.0.get(*k)).map(|c| json!({"id": c.id, "at": c.at, "title": c.title})).collect();
    let id = |k: Option<usize>| k.map(|k| &line.0[k].id);
    let branches: Vec<Value> = drawn
        .iter()
        .map(|d| {
            let n = &d.named;
            json!({"name": n.name, "head": n.head, "at": n.at, "files": d.files, "ahead": d.ahead, "unsaved": d.unsaved,
                "merged": n.merged && d.unsaved == 0, "from": id(d.course.from), "into": id(d.course.into)})
        })
        .collect();
    Ok(json!({"git": true, "folder": folder, "repo": repo, "main": main(&line, here), "commits": commits, "branches": branches,
        "open": more_open, "merged": more_merged}))
}

/// One branch by its name, to look at what it changed or to bring it in.
pub struct One {
    pub head: String,
    /// Where it is checked out, if it is.
    pub folder: Option<PathBuf>,
    /// What it is compared with: where it left the main folder.
    pub base: String,
}
pub async fn one(folder: &Path, name: &str) -> Res<One> {
    let gone = || fail("branch_gone", "找不到这个分支，可能已经删除", "");
    let found = branches(folder).await?.into_iter().find(|b| b.name == name).ok_or_else(gone)?;
    let course = Course::of(folder, &Line::read(folder).await?, &found).await;
    let base = course.base.ok_or_else(|| fail("git_failed", "该分支与主目录没有共同的提交", ""))?;
    Ok(One { head: found.head, folder: found.folder, base })
}

// ---- which of them a run has made

/// The branches there were when a run began.
pub struct Before {
    repo: String,
    names: HashSet<String>,
}
impl Before {
    pub async fn look(folder: &Path) -> Option<Self> {
        let names = names(folder).await?;
        Some(Self { repo: repo(folder).await.ok()?, names })
    }
    /// Those that came since. Others may make some at the same time, so only what this run has spoken of is its own: `said` holds
    /// each command with what it answered.
    pub async fn made(&self, folder: &Path, said: &[(&str, &str)]) -> Option<Made> {
        let new = names(folder).await?.into_iter().filter(|n| !self.names.contains(n));
        let mut names: Vec<String> = new.filter(|n| said.iter().any(|(command, output)| speaks_of(n, command, output))).collect();
        names.sort();
        (!names.is_empty()).then(|| Made { repo: self.repo.clone(), names })
    }
}
async fn names(folder: &Path) -> Option<HashSet<String>> {
    let said = git(folder, &["for-each-ref", "--format=%(refname:lstrip=2)", "refs/heads"]).await.ok()?;
    Some(said.lines().map(str::to_owned).collect())
}
fn about(command: &str) -> bool {
    command.contains("git") && ["branch", "worktree", "checkout", "switch"].iter().any(|w| command.contains(w))
}
/// Whether a step may have made a branch at all, so that not every one is looked into.
pub fn may_make(command: &str, output: &str) -> bool {
    about(command) || output.contains("new branch")
}
fn speaks_of(name: &str, command: &str, output: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || "-_/.".contains(c);
    let holds =
        |text: &str| text.match_indices(name).any(|(at, _)| !text[..at].ends_with(part) && !text[at + name.len()..].starts_with(part));
    // A list of branches names those of others too; only what Git says of a new one counts.
    about(command) && holds(command) || output.lines().any(|l| l.contains("new branch") && holds(l))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const ME: [&str; 4] = ["-c", "user.name=x", "-c", "user.email=x@localhost"];

    async fn commit(folder: &Path, file: &str, title: &str, at: i64) -> String {
        fs::write(folder.join(file), title).unwrap();
        git(folder, &["add", "-A"]).await.unwrap();
        let date = format!("{at} +0000");
        let args = [&ME[..], &["commit", "-q", "-m", title, "--date", &date]].concat();
        git(folder, &args).await.unwrap();
        head(folder, "HEAD").await.unwrap()
    }

    #[tokio::test]
    async fn branches_leave_the_line_and_come_back() {
        let top = std::env::temp_dir().join(format!("fan-tree-{}", crate::setup::random_hex(4).unwrap()));
        let (main, data) = (top.join("main dir"), top.join("data"));
        fs::create_dir_all(main.join("sub")).unwrap();
        fs::write(main.join("读我.md"), "1").unwrap();

        // Without Git only what lies there.
        let seen = tree(&main, None, &[], &data).await.unwrap();
        assert!(seen["git"] == false && seen["entries"][0] == json!({"name": "sub", "folder": true, "git": false}), "{seen}");
        assert_eq!(seen["entries"][1]["name"], "读我.md");
        git(&main, &["init", "-q", "-b", "main"]).await.unwrap();
        assert_eq!(tree(&main, None, &[], &data).await.unwrap()["branches"], json!([]), "before the first commit");

        let first = commit(&main, "a.txt", "第一个", 1).await;
        git(&main, &["checkout", "-q", "-b", "done"]).await.unwrap();
        commit(&main, "b.txt", "做完的", 2).await;
        git(&main, &["checkout", "-q", "main"]).await.unwrap();
        git(&main, &[&ME[..], &["merge", "-q", "--no-ff", "-m", "合并", "done"]].concat()).await.unwrap();
        let merge = head(&main, "HEAD").await.unwrap();
        git(&main, &["branch", "nothing"]).await.unwrap();

        // Made in a checkout of its own: there before it has a commit, and with what is not committed.
        let before = Before::look(&main).await.unwrap();
        let there = top.join("night");
        let command = format!("git worktree add -b feat/night \"{}\"", there.display());
        git(&main, &["worktree", "add", "-q", "-b", "feat/night", &there.to_string_lossy()]).await.unwrap();
        git(&main, &["branch", "feat/other"]).await.unwrap();
        let made = before.made(&main, &[(&command, ""), ("git branch -a", "feat/other")]).await.unwrap();
        assert_eq!(made.names, ["feat/night"], "what somebody else made meanwhile is not its own");
        assert_eq!(made.repo, repo(&there).await.unwrap());
        assert!(before.made(&main, &[("ls", "")]).await.is_none());

        fs::write(there.join("c.txt"), "1").unwrap();
        let find = |seen: &Value, name: &str| seen["branches"].as_array().unwrap().iter().find(|b| b["name"] == name).cloned();
        let seen = tree(&main, None, &[], &data).await.unwrap();
        let night = find(&seen, "feat/night").unwrap();
        assert!(night["files"] == 1 && night["merged"] == false && night["from"] == json!(merge), "{night}");
        let done = find(&seen, "done").unwrap();
        assert!(done["merged"] == true && done["from"] == json!(first) && done["into"] == json!(merge), "{done}");
        assert!(find(&seen, "nothing").is_none() && seen["merged"].as_array().unwrap().iter().any(|b| b["name"] == "nothing"));
        assert!(find(&tree(&main, None, &["nothing".into()], &data).await.unwrap(), "nothing").is_some(), "its own is always there");
        assert_eq!(seen["commits"].as_array().unwrap().len(), 2);

        // The line goes on; the branch stays where it began.
        commit(&there, "c.txt", "夜间", 3).await;
        commit(&main, "d.txt", "别的", 4).await;
        let seen = tree(&main, None, &[], &data).await.unwrap();
        let night = find(&seen, "feat/night").unwrap();
        assert!(night["ahead"] == 1 && night["files"] == 1 && night["from"] == json!(merge), "{night}");
        assert_eq!(one(&main, "done").await.unwrap().base, first);
        assert_eq!(one(&main, "gone").await.err().unwrap().code, "branch_gone");
        let _ = fs::remove_dir_all(top);
    }

    #[test]
    fn a_name_is_whole() {
        assert!(speaks_of("feat/a", "git switch -c feat/a", ""));
        assert!(!speaks_of("feat/a", "git switch -c feat/ab", "") && !speaks_of("feat/a", "echo feat/a", ""));
        assert!(speaks_of("feat/a", "./begin.sh", "Preparing worktree (new branch 'feat/a')"));
    }
}
