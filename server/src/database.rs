//! PostgreSQL of our own: unpacked files, a folder of its own, reachable only from this computer. Another one that is installed
//! here is neither used nor touched.
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use tokio::process::Command;

use crate::place::{Config, Place, Res, any_free, is_free, program, said, said_into, text};

const USER: &str = "fan";
const NAME: &str = "fan";
const SHORT: Duration = Duration::from_secs(60);
const LONG: Duration = Duration::from_secs(60 * 60);

pub struct Database {
    bin: PathBuf,
    cluster: PathBuf,
    log: PathBuf,
    port: u16,
    password: String,
}

impl Database {
    pub fn new(place: &Place, version: &str, config: &Config) -> Res<Self> {
        let plain = Place::new(Some(place.plain()?));
        Ok(Self {
            bin: plain.programs().join(version).join("pgsql/bin"),
            cluster: plain.cluster(),
            log: plain.log("database.log"),
            port: config.database_port,
            password: config.password.clone(),
        })
    }
    pub fn url(&self) -> String {
        format!("postgresql://{USER}:{}@127.0.0.1:{}/{NAME}", self.password, self.port)
    }
    fn tool(&self, name: &str) -> Command {
        let mut command = program(&self.bin.join(name).with_extension("exe"));
        // What its owner set for a database of their own is not meant for this one.
        for (name, _) in std::env::vars_os().filter(|(n, _)| n.to_string_lossy().to_uppercase().starts_with("PG")) {
            command.env_remove(name);
        }
        command
    }
    /// One that talks with the running database.
    fn client(&self, name: &str) -> Command {
        let mut command = self.tool(name);
        command.env("PGPASSWORD", &self.password).env("PGCLIENTENCODING", "UTF8").env("LC_MESSAGES", "C");
        command.args(["-h", "127.0.0.1", "-p", &self.port.to_string(), "-U", USER, "-w"]);
        command
    }

    /// The folder of the database appears whole or not at all.
    pub async fn create(&self) -> Res<()> {
        if self.cluster.join("PG_VERSION").exists() {
            return Ok(());
        }
        let new = self.cluster.with_extension("part");
        if new.exists() {
            fs::remove_dir_all(&new).map_err(text)?;
        }
        let secret = self.cluster.with_extension("secret");
        fs::write(&secret, &self.password).map_err(text)?;
        let mut command = self.tool("initdb");
        command.arg("-D").arg(&new).arg("--pwfile").arg(&secret);
        command.args(["-U", USER, "-A", "scram-sha-256", "-E", "UTF8", "--locale=C"]).env("LC_MESSAGES", "C");
        let done = said(command, Duration::from_secs(300)).await;
        let _ = fs::remove_file(&secret);
        done.map_err(|e| format!("无法创建数据库：{e}"))?;
        fs::rename(&new, &self.cluster).map_err(text)
    }

    /// Starts it, unless one that was left alone still runs. Its port may be taken by now: then it gets another.
    pub async fn start(&mut self) -> Res<()> {
        if self.is_there().await {
            return self.has_room().await;
        }
        if !is_free(self.port) {
            self.port = any_free()?;
        }
        if self.launch().await.is_err() {
            // After a power cut the number in this file may belong to another program by now. A database that really runs still
            // holds its memory, and a second one would refuse to start.
            let _ = fs::remove_file(self.cluster.join("postmaster.pid"));
            self.launch().await?;
        }
        self.has_room().await
    }
    pub fn port(&self) -> u16 {
        self.port
    }
    async fn launch(&self) -> Res<()> {
        let mut command = self.tool("pg_ctl");
        // Room for the log of one start: it begins again when it has grown.
        if fs::metadata(&self.log).is_ok_and(|m| m.len() > 10 << 20) {
            let _ = fs::remove_file(&self.log);
        }
        command.args(["start", "-w", "-t", "60", "-D"]).arg(&self.cluster).arg("-l").arg(&self.log);
        command.arg("-o").arg(format!("-p {} -c listen_addresses=127.0.0.1 -c lc_messages=C -c timezone=UTC", self.port));
        // It hands its output on to the database, which would hold a pipe open for ever.
        command.stdout(Stdio::null()).stderr(Stdio::null());
        let done = tokio::time::timeout(Duration::from_secs(90), command.status()).await.map_err(|_| "数据库启动超时".to_owned())?;
        if done.map_err(text)?.success() { Ok(()) } else { Err("数据库无法启动".into()) }
    }
    pub async fn is_there(&self) -> bool {
        self.port != 0
            && self.cluster.join("postmaster.pid").exists()
            && said(self.client("pg_isready"), SHORT).await.is_ok()
            && self.rows("SELECT 1").await.is_ok()
    }
    /// The database inside it.
    async fn has_room(&self) -> Res<()> {
        let there = self.rows(&format!("SELECT count(*) FROM pg_database WHERE datname = '{NAME}'")).await?;
        if there.trim() == "0" { self.empty().await } else { Ok(()) }
    }
    async fn empty(&self) -> Res<()> {
        let mut command = self.client("createdb");
        command.args(["--template=template0", NAME]);
        said(command, SHORT).await.map(drop)
    }
    async fn rows(&self, sql: &str) -> Res<String> {
        let mut command = self.client("psql");
        command.args(["-d", "postgres", "-X", "-A", "-t", "-c", sql]);
        said(command, SHORT).await
    }

    pub async fn stop(&self) {
        let mut command = self.tool("pg_ctl");
        command.args(["stop", "-w", "-t", "30", "-m", "fast", "-D"]).arg(&self.cluster).stdout(Stdio::null()).stderr(Stdio::null());
        let _ = tokio::time::timeout(Duration::from_secs(40), command.status()).await;
    }

    /// One consistent moment of everything, readable again before it counts.
    pub async fn save(&self, to: &Path) -> Res<()> {
        let part = to.with_extension("part");
        let mut command = self.client("pg_dump");
        command.args(["--format=custom", "--no-owner", "--no-privileges", NAME]);
        // Handed over as open files: these programs do not know every letter of a name either.
        said_into(command, Some(File::create(&part).map_err(text)?), LONG).await?;
        let mut command = self.tool("pg_restore");
        command.arg("--list").stdin(File::open(&part).map_err(text)?);
        if !said(command, LONG).await?.lines().any(|l| !l.is_empty() && !l.starts_with(';')) {
            return Err("备份为空".into());
        }
        fs::rename(&part, to).map_err(text)
    }
    /// Everything as it was then; nothing of now stays. Nobody else may be using it.
    pub async fn load(&self, from: &Path) -> Res<()> {
        let mut command = self.client("dropdb");
        command.args(["--force", "--if-exists", NAME]);
        said(command, SHORT).await?;
        self.empty().await?;
        let mut command = self.client("pg_restore");
        command.args(["--no-owner", "--no-privileges", "--exit-on-error", "--single-transaction", "-d", NAME]);
        command.stdin(File::open(from).map_err(text)?);
        said(command, LONG).await.map(drop)
    }
}
