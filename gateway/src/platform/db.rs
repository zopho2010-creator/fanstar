//! The database: transactions, and the version numbers everything visible is synchronised by.
//!
//! Every sync scope (a user or a chat) has one row in `scopes` with its newest version. `Tx::bump` raises it and thereby locks
//! the row until the commit, so within a scope versions become visible in order, however many gateways write at once.
use std::{
    collections::{BTreeSet, HashMap},
    ops::{Deref, DerefMut},
};

use sqlx::{PgConnection, PgExecutor, PgPool, Postgres, postgres::PgPoolOptions};

use super::{Fail, Res, q, qa, qs};

pub const CHANNEL: &str = "fan";
pub type Db = PgPool;
/// One connection: whoever takes it reads within the transaction or snapshot of the caller.
pub type Conn = PgConnection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    User,
    Chat,
}

impl Scope {
    fn name(self) -> &'static str {
        if self == Self::User { "user" } else { "chat" }
    }
}

pub async fn open(url: &str, connections: u32) -> Res<Db> {
    let pool = PgPoolOptions::new().max_connections(connections).acquire_timeout(std::time::Duration::from_secs(15)).connect(url).await?;
    // Several gateways may start at once: the migrator holds a lock, the others wait and find it done.
    sqlx::migrate!("./migrations").run(&pool).await.map_err(Fail::broken)?;
    Ok(pool)
}

/// A transaction. Dropping it without `commit` undoes everything.
pub struct Tx {
    inner: sqlx::Transaction<'static, Postgres>,
    revs: HashMap<(Scope, String), i64>,
    last: Option<(Scope, String)>,
    told: BTreeSet<String>,
}

impl Deref for Tx {
    type Target = PgConnection;
    fn deref(&self) -> &PgConnection {
        &self.inner
    }
}
impl DerefMut for Tx {
    fn deref_mut(&mut self) -> &mut PgConnection {
        &mut self.inner
    }
}

impl Tx {
    pub async fn begin(db: &Db) -> Res<Self> {
        Ok(Self { inner: db.begin().await?, revs: HashMap::new(), last: None, told: BTreeSet::new() })
    }

    async fn raise(&mut self, scope: Scope, id: &str) -> Res<i64> {
        let key = (scope, id.to_owned());
        if let Some(rev) = self.revs.get(&key) {
            return Ok(*rev);
        }
        // Always users before chats and each kind in order, or two transactions could wait for each other forever.
        // It happens only when somebody joined in between; a mistake in the code shows up in the log of the tests.
        if self.last.as_ref().is_some_and(|last| *last > key) {
            tracing::error!("scopes locked out of order: {key:?} after {:?}", self.last);
            return Err(Fail::new(409, "try_again", "内容已被他人修改，请重试"));
        }
        let rev: i64 = qs!("INSERT INTO scopes (kind, id, head) VALUES ($1, $2, 1) ON CONFLICT (kind, id) DO UPDATE SET head = scopes.head + 1 RETURNING head", scope.name(), id)
            .fetch_one(&mut *self.inner).await?;
        self.told.insert(format!("{}:{id}", scope.name()));
        self.last = Some(key.clone());
        self.revs.insert(key, rev);
        Ok(rev)
    }

    /// Raise the version of a user (once per transaction) and return it. Locks the user until the commit.
    pub async fn user(&mut self, id: &str) -> Res<i64> {
        self.raise(Scope::User, id).await
    }
    /// The same for a chat. Every user this transaction touches has to be locked before.
    pub async fn chat(&mut self, id: &str) -> Res<i64> {
        self.raise(Scope::Chat, id).await
    }

    pub async fn users<S: AsRef<str>>(&mut self, ids: impl IntoIterator<Item = S>) -> Res<()> {
        let ids: BTreeSet<String> = ids.into_iter().map(|id| id.as_ref().to_owned()).collect();
        for id in ids {
            self.user(&id).await?;
        }
        Ok(())
    }
    pub async fn chats<S: AsRef<str>>(&mut self, ids: impl IntoIterator<Item = S>) -> Res<()> {
        let ids: BTreeSet<String> = ids.into_iter().map(|id| id.as_ref().to_owned()).collect();
        for id in ids {
            self.chat(&id).await?;
        }
        Ok(())
    }

    /// Wake whoever waits for this key when the transaction commits, although nothing visible changed.
    pub fn tell(&mut self, kind: &str, id: &str) {
        self.told.insert(format!("{kind}:{id}"));
    }

    pub async fn commit(mut self) -> Res<()> {
        // Sent by the database at the commit, and not at all when the transaction fails.
        let keys: Vec<String> = self.told.iter().cloned().collect();
        for some in keys.chunks(150) {
            q!("SELECT pg_notify($1, $2)", CHANNEL, some.join(" ")).execute(&mut *self.inner).await?;
        }
        self.inner.commit().await?;
        Ok(())
    }
}

/// Everything read through it is of the same moment. What a page is sent consists of many queries; without this a run could be
/// shown as done before its answer is there.
pub struct Snapshot(sqlx::Transaction<'static, Postgres>);
impl Snapshot {
    pub async fn take(db: &Db) -> Res<Self> {
        Ok(Self(db.begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY").await?))
    }
}
impl Deref for Snapshot {
    type Target = PgConnection;
    fn deref(&self) -> &PgConnection {
        &self.0
    }
}
impl DerefMut for Snapshot {
    fn deref_mut(&mut self) -> &mut PgConnection {
        &mut self.0
    }
}

/// Wake whoever waits for this key, outside a transaction.
pub async fn tell(db: &Db, kind: &str, id: &str) -> Res<()> {
    q!("SELECT pg_notify($1, $2)", CHANNEL, format!("{kind}:{id}")).execute(db).await?;
    Ok(())
}

/// How big the database is, how many connections it has, and how many it allows.
pub async fn usage(db: &Db) -> Res<(i64, i64, i64)> {
    let sql = "SELECT pg_database_size(current_database()), (SELECT count(*) FROM pg_stat_activity WHERE datname = current_database()), current_setting('max_connections')::bigint";
    Ok(qa!(sql).fetch_one(db).await?)
}

pub async fn heads(db: impl PgExecutor<'_>, scope: Scope, ids: &[String]) -> Res<HashMap<String, i64>> {
    let rows: Vec<(String, i64)> =
        qa!("SELECT id, head FROM scopes WHERE kind = $1 AND id = ANY($2)", scope.name(), ids).fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}
