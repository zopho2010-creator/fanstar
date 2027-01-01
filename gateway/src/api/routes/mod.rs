//! The public interface. It checks the shape of a request and calls a module; decisions are made there.
mod auth;
mod bots;
mod chats;
pub mod files;
mod friends;
mod groups;
mod live;
mod messages;

use axum::{
    Router,
    extract::{Path, State},
};
use serde::{Deserialize, Deserializer};

use crate::platform::{App, Fail, Res};

pub use files::{file_headers, relay_held, send_file};

type S = State<App>;
type Id = Path<String>;

pub fn routes() -> Router<App> {
    Router::new()
        .merge(auth::routes())
        .merge(friends::routes())
        .merge(bots::routes())
        .merge(chats::routes())
        .merge(groups::routes())
        .merge(messages::routes())
        .merge(files::routes())
        .merge(live::routes())
}

/// A field that is missing (leave it), null (take it away) or a value.
fn given<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

pub(in crate::api) fn few(ids: &[String], most: usize) -> Res<()> {
    if ids.len() <= most { Ok(()) } else { Err(Fail::new(422, "invalid", "选择数量过多")) }
}
