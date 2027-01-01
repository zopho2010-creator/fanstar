//! What takes up the context of a conversation: asked of the program itself, beside the conversation, which stays as it is.
use fan_protocol::{Contents, HostError, Spec, kit::Secrets};

use crate::{
    accounts,
    git::{self, fail},
    harness::{self, Job},
    kit,
    runs::Host,
};

impl Host {
    pub async fn weigh(&self, spec: &Spec) -> Result<Contents, HostError> {
        let unknown = |why: &str| fail("not_told", "该程序不提供明细", why);
        let adapter = harness::by_id(&spec.harness).ok_or_else(|| unknown("not there"))?;
        let harness::Place::At(program) = self.locate(&*adapter) else { return Err(unknown("not there")) };
        let account = self.furnished(&*adapter, spec.account.as_deref()).map_err(|e| unknown(&e))?;
        let folder = self.place(&spec.place).map_err(|t| fail(t.reason, "找不到工作目录", t.detail))?;
        let cwd = git::workplace(&folder, spec.worktree.as_ref(), &self.setup.data).await;
        // Not while its program is being replaced.
        let gate = self.gate(adapter.id());
        let _in_use = gate.read().await;
        let temp = self.setup.data.join("probe").join(adapter.id());
        std::fs::create_dir_all(&temp).map_err(|e| fail("host_failed", "电脑端出错", e.to_string()))?;
        // The servers of the pack are left out: starting them may do something.
        let kit = kit::lay_out(self, &*adapter, &spec.kit, &Secrets::default(), spec.permission).await.folder;
        let job = Job {
            spec,
            cwd: &cwd,
            dirs: &[],
            temp: &temp,
            log: &temp.join("harness.log"),
            servers: &[],
            kit: kit.as_deref(),
            api: None,
            account: account.as_deref(),
            room: None,
        };
        let question = adapter.weigh(&job).ok_or_else(|| unknown("no question for it"))?;
        let mut command = harness::run(&*adapter, &program, account.as_deref());
        command.args(question.args).current_dir(&cwd);
        let said = accounts::talk(command, &question.talk).await.map_err(|why| unknown(&why))?;
        adapter.weighed(&said).ok_or_else(|| unknown("no answer that is understood"))
    }
}
