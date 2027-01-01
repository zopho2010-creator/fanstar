//! Systems without rooms.
use super::{Inside, Plan};
use crate::setup::Res;

pub struct Room {
    pub address: String,
    pub inside: Inside,
}
impl Room {
    #[allow(clippy::unused_async, reason = "elsewhere it waits")]
    pub async fn open(_: Plan) -> Res<Self> {
        Err("这台电脑的系统暂不支持沙箱".into())
    }
}
pub fn tidy(_: &std::path::Path) {}
