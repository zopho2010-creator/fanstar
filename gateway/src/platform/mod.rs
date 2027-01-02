//! Database, notices, files and push. Knows nothing about the business.
pub mod bus;
pub mod config;
pub mod db;
pub mod errors;
pub mod files;
pub mod ids;
pub mod keeper;
pub mod net;
pub mod push;
pub mod share;
pub mod stats;
pub mod trace;
pub mod vault;
pub mod words;

pub use db::{Conn, Db, Tx};
pub use errors::{Fail, Res, not_found};
pub use ids::{DAY, MINUTE, new_id, now, sha256_hex, token};

/// What every module needs. Cheap to clone.
#[derive(Clone)]
pub struct App {
    pub db: Db,
    pub files: files::Files,
    pub config: std::sync::Arc<config::Config>,
    pub hub: bus::Hub,
    pub stats: stats::Stats,
    pub vault: vault::Vault,
    /// What many pages are told at once.
    pub share: share::Share,
}

macro_rules! q { ($sql:expr $(, $arg:expr)* $(,)?) => { sqlx::query($sql)$(.bind($arg))* }; }
/// One column of each row.
macro_rules! qs { ($sql:expr $(, $arg:expr)* $(,)?) => { sqlx::query_scalar($sql)$(.bind($arg))* }; }
/// Whole rows, as tuples or structs.
macro_rules! qa { ($sql:expr $(, $arg:expr)* $(,)?) => { sqlx::query_as($sql)$(.bind($arg))* }; }
pub(crate) use {q, qa, qs};
