//! Branches for Bots that would otherwise write into the same folder, and what has changed in a folder.
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use fan_protocol::{HostError, Shared, Worktree};
use serde_json::{Value, json};
use tokio::process::Command;

use crate::{proc, setup::plain};

type Res<T> = Result<T, HostError>;

/// Texts of this size are shown; longer ones are only named.
const SHOWN: usize = 300_000;
const MANY: usize = 500;

pub fn fail(code: &str, message: impl Into<String>, detail: impl Into<String>) -> HostError {
    HostError { code: code.into(), message: message.into(), detail: Some(detail.into()).filter(|d| !d.is_empty()) }
}

/// Never asks for a password, starts no hooks and no programs a repository names for comparing files.
async fn git_bytes(folder: &Path, args: &[&str]) -> Res<Vec<u8>> {
    run(folder, args, Duration::from_secs(25), &[]).await
}
async fn run(folder: &Path, args: &[&str], most: Duration, env: &[(&str, &str)]) -> Res<Vec<u8>> {
    let mut command = Command::new("git");
    command.args(["-c", "core.hooksPath=", "-c", "core.quotepath=off", "-c", "core.fsmonitor=false", "-C"]).arg(folder).args(args);
    command.env("GIT_TERMINAL_PROMPT", "0").env("GIT_OPTIONAL_LOCKS", "0").env("LC_ALL", "C").envs(env.iter().copied());
    let output = tokio::time::timeout(most, proc::hidden(&mut command).output()).await;
    let output =
        output.map_err(|_| fail("git_slow", "Git 响应超时", ""))?.map_err(|e| fail("no_git", "这台电脑没有安装 Git", e.to_string()))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let said = [output.stderr, output.stdout].map(|t| String::from_utf8_lossy(&t).trim().to_owned()).join("\n");
        Err(fail("git_failed", "Git 执行失败", said.trim()))
    }
}
pub async fn git(folder: &Path, args: &[&str]) -> Res<String> {
    git_bytes(folder, args).await.map(|out| String::from_utf8_lossy(&out).trim_end().to_owned())
}

pub async fn root(folder: &Path) -> Res<PathBuf> {
    git(folder, &["rev-parse", "--show-toplevel"])
        .await
        .map(PathBuf::from)
        .map_err(|e| if e.code == "git_failed" { fail("not_git", "这个目录不是 Git 仓库", "") } else { e })
}
pub async fn head(folder: &Path, name: &str) -> Res<String> {
    git(folder, &["rev-parse", "--verify", &format!("{name}^{{commit}}")]).await
}
/// How many commits the second one has that the first one has not.
pub async fn ahead(folder: &Path, from: &str, to: &str) -> Res<u64> {
    Ok(git(folder, &["rev-list", "--count", &format!("{from}..{to}")]).await?.parse().unwrap_or(0))
}
async fn is_clean(folder: &Path, also_new: bool) -> Res<bool> {
    let new = if also_new { "--untracked-files=normal" } else { "--untracked-files=no" };
    Ok(git(folder, &["status", "--porcelain", new]).await?.is_empty())
}

/// A branch of its own beside the folder the owner chose.
pub struct Branch {
    main: PathBuf,
    /// The checkout of the branch.
    top: PathBuf,
    /// The same folder inside it.
    pub folder: PathBuf,
    name: String,
}

impl Branch {
    async fn find(folder: &Path, tree: &Worktree, data: &Path) -> Res<Self> {
        let fine = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_/".contains(c)) && !t.starts_with('-');
        if !fine(&tree.name) || tree.name.contains('/') || !fine(&tree.branch) {
            return Err(fail("git_failed", "分支名称无效", ""));
        }
        let main = root(folder).await?;
        let below = real(folder).strip_prefix(real(&main)).map(Path::to_owned).unwrap_or_default();
        let top = Self::checkout(&main, tree, data).await?;
        Ok(Self { main, folder: top.join(below), top, name: tree.branch.clone() })
    }

    /// The name stands for a chat and a Bot, and the owner may choose a folder of another repository for them. The checkout of the
    /// earlier one then stays as it is, and this one gets its own.
    async fn checkout(main: &Path, tree: &Worktree, data: &Path) -> Res<PathBuf> {
        let usual = data.join("worktrees").join(&tree.name);
        // The same folder can be written in more than one way.
        let whose = async |folder: &Path| {
            let said = git(folder, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?;
            Ok::<_, HostError>(std::fs::canonicalize(&said).unwrap_or_else(|_| said.into()))
        };
        let mine = whose(main).await?;
        let own = data.join("worktrees").join(format!("{}-{}", tree.name, &crate::setup::sha256(mine.to_string_lossy().as_bytes())[..8]));
        let taken = usual.join(".git").exists() && whose(&usual).await.ok().as_ref() != Some(&mine);
        Ok(if taken || own.join(".git").exists() { own } else { usual })
    }

    /// The branch as it is before a run: there, and with everything that is new in the main folder, if that is possible.
    /// Also says what could not be done. `others`: commits from elsewhere that everybody goes on from.
    pub async fn prepare(folder: &Path, tree: &Worktree, data: &Path, others: &[String]) -> Res<(Self, Option<String>)> {
        let branch = Self::find(folder, tree, data).await?;
        let base = head(&branch.main, "HEAD").await.map_err(|e| fail("no_commit", "这个仓库还没有提交", e.detail.unwrap_or_default()))?;
        let top = branch.top.to_string_lossy().to_string();
        if !branch.top.join(".git").exists() {
            let _ = git(&branch.main, &["worktree", "prune"]).await;
            if head(&branch.main, &branch.name).await.is_ok() {
                git(&branch.main, &["worktree", "add", &top, &branch.name]).await?;
            } else {
                git(&branch.main, &["worktree", "add", "-b", &branch.name, &top, &base]).await?;
            }
        }
        let mut note = None;
        for (whose, base) in std::iter::once(("主目录", &base)).chain(others.iter().map(|o| ("群仓库", o))) {
            if ahead(&branch.top, "HEAD", base).await? == 0 {
                continue;
            }
            if !is_clean(&branch.top, false).await? {
                note = Some(format!("{whose}有新的提交，但该分支有未提交的改动，暂未同步"));
            } else if branch.commit(&["merge", "--no-edit", base]).await.is_err() {
                let _ = git(&branch.top, &["merge", "--abort"]).await;
                note = Some(format!("{whose}有新的提交，与该分支存在冲突，暂未同步"));
            }
        }
        std::fs::create_dir_all(&branch.folder).map_err(|e| fail("directory_missing", "找不到工作目录", e.to_string()))?;
        Ok((branch, note))
    }

    /// A commit in the name of the owner, if Git knows one.
    async fn commit(&self, args: &[&str]) -> Res<String> {
        let named = git(&self.top, &["config", "user.email"]).await.is_ok_and(|n| !n.is_empty());
        let own = ["-c", "user.name=fan", "-c", "user.email=fan@localhost"];
        let args = if named { args.to_vec() } else { [&own[..], args].concat() };
        git(&self.top, &args).await
    }

    /// After a run everything is committed to the branch. The main folder is not touched.
    pub async fn finish(&self, message: &str) -> Res<Value> {
        git(&self.top, &["add", "-A"]).await?;
        if !is_clean(&self.top, true).await? {
            self.commit(&["commit", "--no-verify", "-q", "-m", message]).await?;
        }
        self.state().await
    }

    /// Not a tag of the same name.
    fn at(&self) -> String {
        format!("refs/heads/{}", self.name)
    }
    async fn state(&self) -> Res<Value> {
        let base = git(&self.main, &["merge-base", "HEAD", &self.at()]).await?;
        let files = git(&self.main, &["diff", "--name-only", &base, &self.at()]).await?.lines().count();
        Ok(json!({
            "name": self.name,
            "head": head(&self.main, &self.at()).await?,
            "ahead": ahead(&self.main, "HEAD", &self.at()).await?,
            "files": files,
        }))
    }

    async fn check_seen(&self, seen: &str) -> Res<()> {
        let now = head(&self.main, &self.at()).await?;
        if now == seen { Ok(()) } else { Err(fail("branch_changed", "分支有新的改动，请重新查看后再操作", "")) }
    }

    /// Into the main folder, or not at all: with a conflict it stays as it was.
    async fn merge(&self, seen: &str) -> Res<Value> {
        self.check_seen(seen).await?;
        if ahead(&self.main, "HEAD", &self.at()).await? > 0 {
            if !is_clean(&self.main, false).await? {
                return Err(fail("main_dirty", "主目录有未提交的改动，请先处理再合并", ""));
            }
            let message = format!("Merge {}", self.name);
            let main = Self { top: self.main.clone(), ..self.copy() };
            if let Err(error) = main.commit(&["merge", "--no-ff", "-m", &message, seen]).await {
                let _ = git(&self.main, &["merge", "--abort"]).await;
                return Err(fail("conflict", "与主目录存在冲突，未合并，主目录未变更", error.detail.unwrap_or_default()));
            }
        }
        Ok(json!({"branch": self.state().await?}))
    }
    fn copy(&self) -> Self {
        Self { main: self.main.clone(), top: self.top.clone(), folder: self.folder.clone(), name: self.name.clone() }
    }

    async fn discard(&self, seen: &str) -> Res<Value> {
        self.check_seen(seen).await?;
        let base = head(&self.main, "HEAD").await?;
        git(&self.top, &["reset", "-q", "--hard", &base]).await?;
        git(&self.top, &["clean", "-q", "-fd"]).await?;
        Ok(json!({"branch": self.state().await?}))
    }
}

// ---- the repository of a group

/// Only the network, never a program or a folder of this computer an address may name.
const WAYS: &str = if cfg!(test) { "https:ssh:file" } else { "https:ssh" };
const MAIN: &str = "refs/remotes/shared/main";

/// Uses the login this computer has, and never asks for one.
async fn talk(folder: &Path, args: &[&str]) -> Res<String> {
    let ssh = match std::env::var("GIT_SSH_COMMAND") {
        Ok(own) => own,
        Err(_) => git(folder, &["config", "--global", "core.sshCommand"]).await.unwrap_or_else(|_| "ssh".into()),
    };
    let env = [("GIT_ALLOW_PROTOCOL", WAYS), ("GCM_INTERACTIVE", "never"), ("GIT_SSH_COMMAND", &*format!("{ssh} -o BatchMode=yes"))];
    let out = run(folder, args, Duration::from_secs(120), &env).await.map_err(|e| {
        let said = e.detail.clone().unwrap_or_default();
        let refused = [
            "Authentication failed",
            "Permission denied",
            "could not read Username",
            "terminal prompts disabled",
            "not found",
            "403",
            "Access denied",
        ];
        match e.code.as_str() {
            "git_failed" if refused.iter().any(|t| said.contains(t)) => {
                fail("no_access", "这台电脑的 Git 登录没有这个仓库的权限，或者仓库不存在", said)
            }
            "git_failed" => fail("unreachable", "无法连接群仓库", said),
            _ => e,
        }
    })?;
    Ok(String::from_utf8_lossy(&out).trim_end().to_owned())
}
fn theirs(branch: &str) -> String {
    format!("refs/remotes/shared/{branch}")
}

fn fine_ref(t: &str) -> bool {
    !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_/".contains(c)) && !t.starts_with('-') && !t.contains("..")
}

/// Gets what the others pushed. Returns the commits everybody goes on from.
pub async fn fetch(folder: &Path, shared: &Shared) -> Res<Vec<String>> {
    if !fine_ref(&shared.branch) || shared.follow.as_deref().is_some_and(|f| !fine_ref(f)) {
        return Err(fail("git_failed", "分支名称无效", ""));
    }
    root(folder).await?;
    let branches = "+refs/heads/fan/*:refs/remotes/shared/fan/*";
    let get = |refs: &'static [&'static str]| {
        [&["fetch", "-q", "--no-tags", "--no-recurse-submodules", "--no-write-fetch-head", "--prune", "--", &*shared.url][..], refs]
            .concat()
    };
    match talk(folder, &get(&["+HEAD:refs/remotes/shared/main", "+refs/heads/fan/*:refs/remotes/shared/fan/*"])).await {
        Err(e) if e.detail.as_ref().is_some_and(|d| d.contains("couldn't find remote ref")) => {
            // Nothing is in it yet, or no main branch.
            talk(
                folder,
                &[&["fetch", "-q", "--no-tags", "--no-recurse-submodules", "--no-write-fetch-head", "--", &*shared.url][..], &[branches]]
                    .concat(),
            )
            .await?;
            let _ = git(folder, &["update-ref", "-d", MAIN]).await;
        }
        got => drop(got?),
    }
    let mut out = Vec::new();
    let own = head(folder, "HEAD").await.map_err(|e| fail("no_commit", "这个仓库还没有提交", e.detail.unwrap_or_default()))?;
    for name in std::iter::once(MAIN.to_owned()).chain(shared.follow.as_deref().map(theirs)) {
        let Ok(at) = head(folder, &name).await else { continue };
        if git(folder, &["merge-base", &own, &at]).await.is_err() {
            return Err(fail("other_project", "工作目录与群仓库不是同一个项目", ""));
        }
        out.push(at);
    }
    Ok(out)
}

/// Pushes what this Bot committed, after `fetch` worked. False: there was nothing new.
pub async fn push(folder: &Path, shared: &Shared) -> Res<bool> {
    if !fine_ref(&shared.branch) {
        return Err(fail("git_failed", "分支名称无效", ""));
    }
    let (own, known) = (head(folder, "HEAD").await?, head(folder, &theirs(&shared.branch)).await.ok());
    let new = match (&known, head(folder, MAIN).await) {
        (Some(known), _) => *known != own,
        (None, Ok(main)) => ahead(folder, &main, &own).await? > 0,
        (None, Err(_)) => true,
    };
    if !new {
        return Ok(false);
    }
    // It may have been thrown away and begun again; but nothing somebody else put there is lost.
    let (to, known) = (format!("refs/heads/{}", shared.branch), known.unwrap_or_default());
    talk(folder, &["push", "-q", "--no-verify", &format!("--force-with-lease={to}:{known}"), "--", &shared.url, &format!("{own}:{to}")])
        .await
        .map_err(|e| {
            if e.detail.as_ref().is_some_and(|d| d.contains("stale info")) {
                fail("branch_changed", "群仓库中的该分支已被他人修改，未推送", "")
            } else {
                e
            }
        })?;
    let _ = git(folder, &["update-ref", &theirs(&shared.branch), &own]).await;
    Ok(true)
}

/// Where a Bot works: the folder, or the same folder in its branch.
struct Place {
    folder: PathBuf,
    /// What changes are compared with.
    base: String,
    branch: Option<Branch>,
    /// The commit to read from when the branch is not checked out anywhere.
    at: Option<String>,
}
/// `name`: another branch than the one that is worked on here.
async fn place(folder: &Path, tree: Option<&Worktree>, name: Option<&str>, data: &Path) -> Res<Place> {
    if let Some(name) = name {
        return named(folder, name).await;
    }
    if let Some(tree) = tree {
        let branch = Branch::find(folder, tree, data).await?;
        if branch.top.join(".git").exists() {
            let base = git(&branch.main, &["merge-base", "HEAD", &branch.name]).await?;
            return Ok(Place { folder: branch.folder.clone(), base, branch: Some(branch), at: None });
        }
    }
    root(folder).await?;
    // Before the first commit everything is new.
    let base = head(folder, "HEAD").await.unwrap_or_else(|_| "4b825dc642cb6eb9a060e54bf8d69288fbee4904".into());
    Ok(Place { folder: folder.to_owned(), base, branch: None, at: None })
}

fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).map_or_else(|_| p.to_owned(), |p| plain(&p))
}
async fn named(folder: &Path, name: &str) -> Res<Place> {
    let (main, one) = (root(folder).await?, crate::tree::one(folder, name).await?);
    let below = real(folder).strip_prefix(real(&main)).map(Path::to_owned).unwrap_or_default();
    let top = one.folder.clone().unwrap_or_else(|| main.clone());
    let there = Some(top.join(below)).filter(|f| f.is_dir()).unwrap_or_else(|| top.clone());
    let branch = Branch { main, top, folder: there.clone(), name: name.to_owned() };
    Ok(Place { folder: there, base: one.base, branch: Some(branch), at: one.folder.is_none().then_some(one.head) })
}

/// The folder to look at files in.
pub async fn workplace(folder: &Path, tree: Option<&Worktree>, data: &Path) -> PathBuf {
    place(folder, tree, None, data).await.map_or_else(|_| folder.to_owned(), |p| p.folder)
}

/// A file, unless it is longer than what is shown: a video somebody left in the folder is not read to find that out.
fn short(file: &Path) -> Option<Vec<u8>> {
    let there = std::fs::metadata(file).ok()?;
    if !there.is_file() || there.len() > SHOWN as u64 { None } else { std::fs::read(file).ok() }
}

/// Changed files: `status` is `A`, `M`, `D` or `R`; without `added` it is not text.
pub async fn status(folder: &Path, tree: Option<&Worktree>, name: Option<&str>, data: &Path) -> Res<Value> {
    let place = match place(folder, tree, name, data).await {
        Err(e) if e.code == "not_git" || e.code == "no_git" => return Ok(json!({"git": false, "files": []})),
        place => place?,
    };
    let args = ["diff", "--no-ext-diff", "--no-renames", "--relative"];
    let with = |more: &'static str| [&args[..], &[more, "-z", &place.base], place.at.as_deref().as_slice(), &["--", "."]].concat();
    let (numbers, states) = (git(&place.folder, &with("--numstat")).await?, git(&place.folder, &with("--name-status")).await?);
    let mut states = states.split('\0');
    let states: std::collections::HashMap<&str, &str> =
        std::iter::from_fn(|| Some((states.next()?, states.next()?))).map(|(s, p)| (p, s)).collect();
    let mut files: Vec<Value> = numbers
        .split('\0')
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let (added, removed, path) = (parts.next()?, parts.next()?, parts.next()?);
            Some(json!({"path": path, "status": states.get(path).unwrap_or(&"M"), "added": added.parse::<u64>().ok(), "removed": removed.parse::<u64>().ok()}))
        })
        .collect();
    let new = match place.at {
        Some(_) => String::new(),
        None => git(&place.folder, &["ls-files", "--others", "--exclude-standard", "-z"]).await?,
    };
    files.extend(new.split('\0').filter(|p| !p.is_empty()).map(|path| json!({"path": path, "status": "A", "removed": 0, "new": true})));
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    let total = files.len();
    files.truncate(MANY);
    // Only what is shown is read.
    for file in &mut files {
        if file.as_object_mut().is_some_and(|f| f.remove("new").is_some()) {
            let text = short(&place.folder.join(file["path"].as_str().unwrap_or_default())).filter(|d| !d.contains(&0));
            file["added"] = json!(text.map(|d| String::from_utf8_lossy(&d).lines().count()));
        }
    }
    let mut branch = match &place.branch {
        Some(branch) => Some(branch.state().await?),
        None => None,
    };
    if let (Some(state), Some(_), None) = (&mut branch, name, &place.at) {
        state["unsaved"] = json!(!is_clean(&place.folder, true).await?);
    }
    let on = git(&place.folder, &["branch", "--show-current"]).await?;
    let mut seen = json!({"git": true, "on": on, "files": files, "total": total, "branch": branch});
    if name.is_some() {
        seen["repo"] = json!(crate::tree::repo(&place.folder).await?);
    }
    Ok(seen)
}

/// One file before and after.
pub async fn diff(folder: &Path, tree: Option<&Worktree>, name: Option<&str>, data: &Path, path: &str) -> Res<Value> {
    let place = place(folder, tree, name, data).await?;
    let file = place.folder.join(path);
    if !crate::range::inside(&file, &place.folder, &place.folder) {
        return Err(fail("not_found", "不在工作目录里", ""));
    }
    let at = async |commit: &str| {
        git_bytes(&place.folder, &["show", &format!("{commit}:./{}", path.replace('\\', "/"))]).await.unwrap_or_default()
    };
    let old = at(&place.base).await;
    let new = match &place.at {
        Some(commit) => at(commit).await,
        None if !file.exists() => Vec::new(),
        None => match short(&file) {
            Some(new) => new,
            None => return Ok(json!({"path": path, "binary": true})),
        },
    };
    if old.contains(&0) || new.contains(&0) || old.len() > SHOWN || new.len() > SHOWN {
        return Ok(json!({"path": path, "binary": true}));
    }
    Ok(json!({"path": path, "old": String::from_utf8_lossy(&old), "new": String::from_utf8_lossy(&new)}))
}

pub async fn finish(folder: &Path, tree: Option<&Worktree>, name: Option<&str>, data: &Path, seen: &str, merge: bool) -> Res<Value> {
    if let Some(name) = name {
        let Place { branch: Some(branch), at, .. } = named(folder, name).await? else {
            return Err(fail("no_branch", "找不到这个分支", ""));
        };
        // What lies in a main folder is not all of the branch: throwing it away would take that along.
        if at.is_none()
            && (branch.top == branch.main || real(&branch.top) == real(&branch.main) || !merge && branch.top.join(".git").is_dir())
        {
            return Err(fail("branch_in_use", "主目录正在使用这个分支，请先切换到其他分支", ""));
        }
        if merge && at.is_none() && !is_clean(&branch.top, true).await? {
            return Err(fail("branch_unsaved", "分支里还有未提交的改动，请先让 Bot 提交", ""));
        }
        return match (merge, at) {
            (true, _) => branch.merge(seen).await,
            (false, None) => branch.discard(seen).await,
            (false, Some(_)) => {
                branch.check_seen(seen).await?;
                git(&branch.main, &["update-ref", &branch.at(), &head(&branch.main, "HEAD").await?, seen]).await?;
                Ok(json!({"branch": branch.state().await?}))
            }
        };
    }
    let tree = tree.ok_or_else(|| fail("no_branch", "该 Bot 没有独立分支", ""))?;
    let branch = Branch::find(folder, tree, data).await?;
    if merge { branch.merge(seen).await } else { branch.discard(seen).await }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[tokio::test]
    async fn a_branch_from_beginning_to_end() {
        let root = std::env::temp_dir().join(format!("fan-git-{}", crate::setup::random_hex(4).unwrap()));
        let (main, data) = (root.join("main dir"), root.join("data"));
        fs::create_dir_all(main.join("sub")).unwrap();
        fs::create_dir_all(&data).unwrap();
        let tree = Worktree { branch: "fan/a-b".into(), name: "a-b".into() };
        assert_eq!(Branch::prepare(&main, &tree, &data, &[]).await.err().unwrap().code, "not_git");
        assert_eq!(status(&main, None, None, &data).await.unwrap()["git"], false);
        git(&main, &["init", "-q", "-b", "main"]).await.unwrap();
        assert_eq!(Branch::prepare(&main, &tree, &data, &[]).await.err().unwrap().code, "no_commit");
        let me = ["-c", "user.name=x", "-c", "user.email=x@localhost", "commit", "-q", "-m", "x"];
        fs::write(main.join("sub/一.txt"), "1\n").unwrap();
        git(&main, &["add", "-A"]).await.unwrap();
        git(&main, &me).await.unwrap();

        // Work in the branch leaves the main folder alone.
        let (branch, note) = Branch::prepare(&main.join("sub"), &tree, &data, &[]).await.unwrap();
        assert!(note.is_none() && branch.folder.ends_with("sub"));
        fs::write(branch.folder.join("一.txt"), "1\n2\n").unwrap();
        fs::write(branch.folder.join("新.txt"), "x\n").unwrap();
        let seen = status(&main.join("sub"), Some(&tree), None, &data).await.unwrap();
        assert_eq!(
            seen["files"],
            json!([{"path": "一.txt", "status": "M", "added": 1, "removed": 0}, {"path": "新.txt", "status": "A", "added": 1, "removed": 0}])
        );
        let state = branch.finish("改动").await.unwrap();
        assert!(state["ahead"] == 1 && state["files"] == 2);
        assert_eq!(fs::read_to_string(main.join("sub/一.txt")).unwrap(), "1\n");
        let one = diff(&main.join("sub"), Some(&tree), None, &data, "一.txt").await.unwrap();
        assert!(one["old"].as_str().unwrap().lines().count() == 1 && one["new"].as_str().unwrap().lines().count() == 2);
        assert!(diff(&main.join("sub"), Some(&tree), None, &data, "../../../secret").await.is_err());

        // A conflict changes nothing in the main folder.
        fs::write(main.join("sub/一.txt"), "1\n3\n").unwrap();
        let head = state["head"].as_str().unwrap().to_owned();
        let merge = async |head: &str| finish(&main.join("sub"), Some(&tree), None, &data, head, true).await;
        assert_eq!(merge(&head).await.unwrap_err().code, "main_dirty");
        git(&main, &["add", "-A"]).await.unwrap();
        git(&main, &me).await.unwrap();
        assert_eq!(merge(&head).await.unwrap_err().code, "conflict");
        assert!(is_clean(&main, true).await.unwrap());
        assert!(Branch::prepare(&main.join("sub"), &tree, &data, &[]).await.unwrap().1.is_some());
        assert_eq!(merge("0000").await.unwrap_err().code, "branch_changed");

        // The owner chose a folder of another repository: a branch there, and the one here stays as it is.
        let other = root.join("other");
        fs::create_dir_all(&other).unwrap();
        git(&other, &["init", "-q", "-b", "main"]).await.unwrap();
        fs::write(other.join("别的.txt"), "1\n").unwrap();
        git(&other, &["add", "-A"]).await.unwrap();
        git(&other, &me).await.unwrap();
        for _ in 0..2 {
            let (moved, note) = Branch::prepare(&other, &tree, &data, &[]).await.unwrap();
            assert!(note.is_none() && moved.folder.join("别的.txt").exists() && moved.folder != branch.top);
            fs::write(moved.folder.join("别的.txt"), "2\n").unwrap();
            assert_eq!(status(&other, Some(&tree), None, &data).await.unwrap()["files"][0]["path"], "别的.txt");
            moved.finish("改动").await.unwrap();
        }
        assert_eq!(fs::read_to_string(other.join("别的.txt")).unwrap(), "1\n");
        assert_eq!(Branch::prepare(&main.join("sub"), &tree, &data, &[]).await.unwrap().0.folder, branch.folder);

        // Thrown away, then done again and merged; merging twice does no harm.
        let state = finish(&main.join("sub"), Some(&tree), None, &data, &head, false).await.unwrap();
        assert_eq!(state["branch"]["ahead"], 0);
        let (branch, _) = Branch::prepare(&main.join("sub"), &tree, &data, &[]).await.unwrap();
        fs::write(branch.folder.join("二.txt"), "2\n").unwrap();
        let state = branch.finish("再来").await.unwrap();
        let head = state["head"].as_str().unwrap();
        assert_eq!(merge(head).await.unwrap()["branch"]["ahead"], 0);
        assert_eq!(merge(head).await.unwrap()["branch"]["ahead"], 0);
        assert!(main.join("sub/二.txt").exists());
        let _ = fs::remove_dir_all(root);
    }

    /// Those a Bot made itself, looked at and finished by their names.
    #[tokio::test]
    async fn any_branch_by_its_name() {
        let root = std::env::temp_dir().join(format!("fan-named-{}", crate::setup::random_hex(4).unwrap()));
        let (main, there, data) = (root.join("main"), root.join("there"), root.join("data"));
        fs::create_dir_all(&main).unwrap();
        let me = ["-c", "user.name=x", "-c", "user.email=x@localhost", "commit", "-q", "-m", "x"];
        let commit = async |folder: &Path, name: &str, text: &str| {
            fs::write(folder.join(name), text).unwrap();
            git(folder, &["add", "-A"]).await.unwrap();
            git(folder, &me).await.unwrap();
        };
        git(&main, &["init", "-q", "-b", "main"]).await.unwrap();
        commit(&main, "a.txt", "1\n").await;
        git(&main, &["worktree", "add", "-q", "-b", "feat/a", &there.to_string_lossy()]).await.unwrap();
        // A tag of the same name is not taken for it.
        git(&main, &["tag", "feat/a"]).await.unwrap();
        commit(&there, "b.txt", "1\n").await;
        fs::write(there.join("c.txt"), "新的\n").unwrap();
        // Too long to be shown: named, but not read.
        let long = there.join("long.bin");
        fs::File::create(&long).unwrap().set_len(3 << 30).unwrap();
        let began = std::time::Instant::now();
        let seen = status(&main, None, Some("feat/a"), &data).await.unwrap();
        assert!(seen["total"] == 3 && seen["files"][2]["added"].is_null() && seen["files"][1]["added"] == 1, "{seen}");
        assert_eq!(diff(&main, None, Some("feat/a"), &data, "long.bin").await.unwrap()["binary"], true);
        assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
        fs::remove_file(long).unwrap();
        let look = async |name: &str| status(&main, None, Some(name), &data).await.unwrap();
        let end = async |name: &str, head: &Value, merge: bool| finish(&main, None, Some(name), &data, head.as_str().unwrap(), merge).await;

        let seen = look("feat/a").await;
        assert!(seen["total"] == 2 && seen["branch"]["ahead"] == 1 && seen["branch"]["unsaved"] == true, "{seen}");
        assert_eq!(diff(&main, None, Some("feat/a"), &data, "c.txt").await.unwrap()["new"], "新的\n");
        assert_eq!(end("feat/a", &seen["branch"]["head"], true).await.unwrap_err().code, "branch_unsaved");
        assert!(there.join("c.txt").exists() && !main.join("b.txt").exists());
        commit(&there, "c.txt", "好了\n").await;
        assert_eq!(end("feat/a", &seen["branch"]["head"], true).await.unwrap_err().code, "branch_changed");
        let seen = look("feat/a").await;
        assert_eq!(end("feat/a", &seen["branch"]["head"], true).await.unwrap()["branch"]["ahead"], 0);
        assert_eq!(fs::read_to_string(main.join("c.txt")).unwrap().trim(), "好了");
        assert_eq!(look("feat/a").await["total"], 2, "what it brought in can still be looked at");

        // Not checked out anywhere: read from its commits. Thrown away, nothing of the main folder is touched.
        git(&main, &["checkout", "-q", "-b", "feat/b"]).await.unwrap();
        commit(&main, "a.txt", "2\n").await;
        git(&main, &["checkout", "-q", "main"]).await.unwrap();
        fs::write(main.join("mine.txt"), "1").unwrap();
        let seen = look("feat/b").await;
        assert!(seen["files"][0]["path"] == "a.txt" && seen["total"] == 1, "{seen}");
        let one = diff(&main, None, Some("feat/b"), &data, "a.txt").await.unwrap();
        assert!(one["old"].as_str().unwrap().trim() == "1" && one["new"].as_str().unwrap().trim() == "2");
        assert_eq!(end("feat/b", &seen["branch"]["head"], false).await.unwrap()["branch"]["ahead"], 0);
        assert!(main.join("mine.txt").exists() && fs::read_to_string(main.join("a.txt")).unwrap().trim() == "1");

        // The main folder itself is on it: neither from there nor from another checkout is it emptied.
        git(&main, &["checkout", "-q", "-b", "feat/c"]).await.unwrap();
        let seen = look("feat/c").await;
        for (from, merge) in [(&main, false), (&main, true), (&there, false)] {
            let done = finish(from, None, Some("feat/c"), &data, seen["branch"]["head"].as_str().unwrap(), merge).await;
            assert_eq!(done.unwrap_err().code, "branch_in_use");
        }
        assert!(main.join("mine.txt").exists());
        let _ = fs::remove_dir_all(root);
    }

    /// Two computers and a repository between them.
    #[tokio::test]
    async fn branches_reach_the_other_computer() {
        let root = std::env::temp_dir().join(format!("fan-share-{}", crate::setup::random_hex(4).unwrap()));
        let (hub, a, b) = (root.join("hub"), root.join("a"), root.join("b"));
        for folder in [&hub, &a, &root.join("other"), &root.join("data-b")] {
            fs::create_dir_all(folder).unwrap();
        }
        git(&hub, &["init", "-q", "--bare", "-b", "main"]).await.unwrap();
        let me = ["-c", "user.name=x", "-c", "user.email=x@localhost", "commit", "-q", "-m", "x"];
        let commit = async |folder: &Path, name: &str, text: &str| {
            fs::write(folder.join(name), text).unwrap();
            git(folder, &["add", "-A"]).await.unwrap();
            git(folder, &me).await.unwrap();
        };
        let url = format!("file:///{}", hub.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
        let shared = |branch: &str| Shared { url: url.clone(), branch: branch.into(), follow: Some("fan/lead".into()) };
        let (lead, member) = (shared("fan/lead"), shared("fan/member"));
        git(&a, &["init", "-q", "-b", "main"]).await.unwrap();
        commit(&a, "one.txt", "1\n").await;
        git(&a, &["push", "-q", &url, "main"]).await.unwrap();
        git(&root, &["clone", "-q", &url, "b"]).await.unwrap();

        // Who leads goes on in the folder itself; the other one gets it without doing anything.
        assert_eq!(fetch(&a, &lead).await.unwrap().len(), 1);
        assert!(!push(&a, &lead).await.unwrap(), "nothing new");
        commit(&a, "two.txt", "2\n").await;
        assert!(push(&a, &lead).await.unwrap() && !push(&a, &lead).await.unwrap());
        let tree = Worktree { branch: "fan/member".into(), name: "member".into() };
        let others = fetch(&b, &member).await.unwrap();
        let (branch, note) = Branch::prepare(&b, &tree, &root.join("data-b"), &others).await.unwrap();
        assert!(note.is_none() && branch.folder.join("two.txt").exists() && !b.join("two.txt").exists());
        fs::write(branch.folder.join("three.txt"), "3\n").unwrap();
        branch.finish("改动").await.unwrap();
        assert!(push(&branch.folder, &member).await.unwrap());
        fetch(&a, &lead).await.unwrap();
        assert_eq!(git(&a, &["show", "shared/fan/member:three.txt"]).await.unwrap(), "3");
        assert_eq!(git(&hub, &["--git-dir=.", "log", "--format=%s", "main"]).await.unwrap(), "x", "the main branch is left alone");

        // Begun again it is replaced; what somebody else put there is not.
        git(&branch.folder, &["reset", "-q", "--hard", "HEAD~1"]).await.unwrap();
        commit(&branch.folder, "four.txt", "4\n").await;
        assert!(push(&branch.folder, &member).await.unwrap());
        git(&hub, &["--git-dir=.", "update-ref", "refs/heads/fan/member", "main"]).await.unwrap();
        commit(&branch.folder, "five.txt", "5\n").await;
        assert_eq!(push(&branch.folder, &member).await.unwrap_err().code, "branch_changed");
        let bad_branch = Shared { branch: "--bad".into(), ..member.clone() };
        assert_eq!(push(&branch.folder, &bad_branch).await.unwrap_err().code, "git_failed");

        // Something else, nothing there, or a way that is not allowed.
        let other = root.join("other");
        git(&other, &["init", "-q", "-b", "main"]).await.unwrap();
        commit(&other, "x.txt", "x\n").await;
        assert_eq!(fetch(&other, &member).await.unwrap_err().code, "other_project");
        let gone = Shared { url: format!("{url}-gone"), ..member.clone() };
        assert!(["no_access", "unreachable"].contains(&&*fetch(&b, &gone).await.unwrap_err().code));
        let trick = Shared { url: "ext::cmd /c echo".into(), ..member };
        assert!(fetch(&b, &trick).await.is_err());
        let _ = fs::remove_dir_all(root);
    }
}
