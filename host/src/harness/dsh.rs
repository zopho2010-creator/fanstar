//! DSH speaks the Agent Client Protocol by itself. It is a script for Node, signs in with a key its owner gives it, and says
//! nothing about quotas.
use std::path::{Path, PathBuf};

use fan_protocol::Permission;
use serde_json::{Value, json};

use super::{Adapter, Job, Steer, Used, installed, node};

pub struct Dsh;

impl Adapter for Dsh {
    fn id(&self) -> &str {
        "dsh"
    }
    fn name(&self) -> &str {
        "DSH"
    }
    fn programs(&self) -> Vec<PathBuf> {
        installed("@deepseek-ai/dsh/lib/bin.js")
    }
    fn lacks(&self, _version: &str) -> Option<String> {
        node().is_none().then(|| "需要先安装 Node.js（nodejs.org）".into())
    }
    fn command(&self, program: &Path, _job: &Job) -> (PathBuf, Vec<String>) {
        (node().unwrap_or_else(|| "node".into()), vec![program.to_string_lossy().into(), "--profile".into(), "acp".into()])
    }
    fn env(&self, _program: &Path, job: &Job) -> Vec<(&'static str, String)> {
        let mode = match job.spec.permission {
            Permission::Edits if !job.limited() => "workspace-write",
            Permission::Full if !job.limited() => "danger-full-access",
            _ => "read-only",
        };
        vec![("DSH_PERMISSION_MODE", mode.into())]
    }
    fn hides(&self) -> &'static [&'static str] {
        &["DSH_PERMISSION_MODE"]
    }
    fn mode(&self, _permission: Permission, _limited: bool) -> Option<&str> {
        None
    }
    fn permissions(&self) -> &[Permission] {
        &[Permission::Read, Permission::Edits, Permission::Full]
    }
    fn opening(&self, _job: &Job) -> Value {
        json!({})
    }
    fn role_in_message(&self) -> bool {
        true
    }
    fn folders(&self) -> bool {
        false
    }
    fn used(&self, call: &Value) -> Option<Used> {
        let (name, tool) = call["title"].as_str()?.strip_prefix("mcp__")?.split_once("__")?; // the title is always the name of the tool
        Some(Used::server(name, tool))
    }
    fn steer(&self) -> Steer {
        Steer::No
    }
    fn ranges(&self) -> bool {
        false
    }
    fn reason(&self, error: &str) -> Option<&'static str> {
        let error = error.to_lowercase();
        if ["insufficient balance", "402", "rate limit"].iter().any(|t| error.contains(t)) {
            return Some("quota");
        }
        ["api key", "401", "credential"].iter().any(|t| error.contains(t)).then_some("not_signed_in")
    }
}
