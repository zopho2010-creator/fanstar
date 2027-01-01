//! From a message to a run and back. `advance` is the only place that starts a run, and `settle` the only one that ends it.
mod dispatch;
mod place;
mod settle;

use crate::{
    chat::Chat,
    collab::store::{self, Group},
    platform::{Fail, Res, Tx},
    runs::SlotChange,
};

pub use dispatch::{
    Said, advance, again, aloud, answer, behind, check_context_limit, clear, compact, decide_late, deliver, drop_requests, enter, go_on_in,
    halt, may_ask, open_idle, permit, room, say_now, sessions, shortened, stop, targets, use_session,
};
pub use place::{Aside, ask_there, branch_of, finish_branch, place_of, sees_all, shared_of, tree, workplace, worktree_of};
pub use settle::{Doer, QUIET, ask_if_late, give_up, go_on, lose_forgotten, lose_left, remind, report, touch_waiting_decider};

/// So much may be read in one go.
const BATCH_CHARS: usize = 100_000;

fn paused(value: bool) -> SlotChange {
    SlotChange { paused: Some(value), ..Default::default() }
}

/// Some id in short, for the name of a branch or folder.
fn short(id: &str) -> &str {
    &id[id.len().saturating_sub(8)..]
}

async fn group_of(tx: &mut Tx, chat: &Chat) -> Res<Option<Group>> {
    if chat.kind == "group" { store::group(tx, &chat.id).await } else { Ok(None) }
}

pub fn no_computer() -> Fail {
    Fail::new(409, "no_computer", "该 Bot 不在电脑上运行，没有文件")
}
