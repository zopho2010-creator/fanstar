use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, LazyLock, Mutex, Once,
        atomic::{AtomicBool, AtomicU16, Ordering::SeqCst},
    },
    time::Duration,
};

use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, Connection, PgConnection, PgPool};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::{Page, locked, random};

static ROOT: LazyLock<PathBuf> = LazyLock::new(|| Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace").to_owned());
/// So many worlds at once; the database has a limited number of connections.
static ROOM: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(4)));
static BUILD: Once = Once::new();

/// Whatever the tests start ends with them, also when they crash.
#[cfg(windows)]
fn end_together() {
    static JOB: LazyLock<win32job::Job> = LazyLock::new(|| {
        let mut limits = win32job::ExtendedLimitInfo::new();
        limits.limit_kill_on_job_close();
        let job = win32job::Job::create_with_limit_info(&limits).expect("a job");
        job.assign_current_process().expect("in the job");
        job
    });
    LazyLock::force(&JOB);
}
#[cfg(not(windows))]
fn end_together() {}

/// Every test runs against two gateways: what works only on a single server fails here.
pub struct World {
    pub db: PgPool,
    pub folder: PathBuf,
    pub password: String,
    pub ports: [u16; 2],
    name: String,
    base: String,
    extra_env: Vec<(String, String)>,
    gateways: Mutex<[Option<Child>; 2]>,
    /// Errors in the log are expected here.
    pub noisy: AtomicBool,
    _room: OwnedSemaphorePermit,
}

/// Below what the system hands out by itself, or something else could take it before the gateway does.
fn port() -> u16 {
    static NEXT: LazyLock<AtomicU16> = LazyLock::new(|| AtomicU16::new(20_000 + (random() % 10_000) as u16));
    let free = |port: &u16| std::net::TcpListener::bind(("127.0.0.1", *port)).is_ok();
    (0..1000).map(|_| NEXT.fetch_add(1, SeqCst)).find(free).expect("a free port")
}

fn database_url() -> String {
    let file = fs::read_to_string(ROOT.join(".env")).unwrap_or_default();
    let from_file =
        || file.lines().find_map(|l| l.trim_start_matches('\u{feff}').strip_prefix("FAN_DATABASE_URL=")).map(|v| v.trim().to_owned());
    env::var("FAN_DATABASE_URL").ok().or_else(from_file).expect("FAN_DATABASE_URL is missing, see .env.example")
}

/// A program under test, always as it is in the source now.
pub fn program(name: &str) -> PathBuf {
    BUILD.call_once(|| {
        let done =
            Command::new(env!("CARGO")).args(["build", "--workspace", "--bins", "--quiet"]).current_dir(&*ROOT).status().expect("cargo");
        assert!(done.success(), "the programs do not compile");
    });
    let file = |name: &str| format!("{name}{}", env::consts::EXE_SUFFIX);
    let own = env::current_exe().expect("own path");
    own.ancestors().find(|p| p.join(file("fan-gateway")).is_file()).expect("the folder of the programs").join(file(name))
}

impl World {
    pub async fn start() -> Arc<Self> {
        Self::start_with(&[]).await
    }
    pub async fn start_with(extra_env: &[(&str, &str)]) -> Arc<Self> {
        end_together();
        let room = ROOM.clone().acquire_owned().await.expect("room");
        let url = database_url();
        let base = url.rsplit_once('/').expect("database url").0.to_owned();
        let name = format!("fan_test_{}_{:x}", std::process::id(), random() as u32);
        let mut admin = PgConnection::connect(&url).await.expect("the database is running (tools/pg.ps1 start)");
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE {name}"))).execute(&mut admin).await.expect("a test database");
        let folder = env::temp_dir().join(&name);
        fs::create_dir_all(&folder).expect("a test folder");
        let world = Arc::new(Self {
            db: PgPool::connect_lazy(&format!("{base}/{name}")).expect("url"),
            folder,
            password: format!("test-{:x}", random()),
            ports: [port(), port()],
            name,
            base,
            extra_env: extra_env.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
            gateways: Mutex::new([None, None]),
            noisy: false.into(),
            _room: room,
        });
        tokio::join!(world.run(0), world.run(1)); // both at once: only one may build the tables
        let mut admin = world.command();
        admin.args(["admin", "boss"]).env("FAN_ADMIN_PASSWORD", &world.password).stdout(Stdio::null());
        assert!(admin.status().expect("admin").success());
        world
    }

    fn command(&self) -> Command {
        let mut command = Command::new(program("fan-gateway"));
        command
            .current_dir(&self.folder)
            .env("FAN_DATABASE_URL", self.database())
            .env("FAN_DATABASE_CONNECTIONS", "5")
            .env("FAN_DATA_DIR", self.folder.join("data"))
            .env("FAN_WEB_DIST", ROOT.join("web/dist"))
            .env("FAN_PUSH_HOSTS", "127.0.0.1")
            .env("FAN_API_HOSTS", "127.0.0.1")
            .env("FAN_PROXIES", "127.0.0.1");
        for (k, v) in &self.extra_env {
            command.env(k, v);
        }
        command
    }

    /// What both gateways have written so far.
    pub fn log(&self) -> String {
        fs::read_to_string(self.folder.join("log.txt")).unwrap_or_default()
    }
    pub fn database(&self) -> String {
        format!("{}/{}", self.base, self.name)
    }
    pub fn url(&self, i: usize) -> String {
        format!("http://127.0.0.1:{}", self.ports[i])
    }

    /// Start a gateway (again).
    pub async fn run(&self, i: usize) {
        let log = fs::File::options().create(true).append(true).open(self.folder.join("log.txt")).expect("log");
        let child = self.command().args(["--port", &self.ports[i].to_string()]).stdout(Stdio::null()).stderr(log).spawn().expect("gateway");
        locked(&self.gateways)[i] = Some(child);
        let url = format!("{}/api/health", self.url(i));
        for _ in 0..600 {
            if reqwest::get(&url).await.is_ok_and(|r| r.status() == 200) {
                return;
            }
            if let Some(end) = locked(&self.gateways)[i].as_mut().and_then(|c| c.try_wait().ok()?) {
                panic!("the gateway ended with {end} while it started: {}", self.log());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the gateway does not start");
    }

    pub fn kill(&self, i: usize) {
        if let Some(mut child) = locked(&self.gateways)[i].take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Somebody who is not signed in, with an app.
    pub fn anyone(&self) -> reqwest::Client {
        let headers = [("authorization", "Bearer none"), ("x-fan-client", "ios/1")];
        let headers = headers.into_iter().map(|(k, v)| (k.parse().expect("name"), v.parse().expect("value"))).collect();
        reqwest::Client::builder().default_headers(headers).timeout(Duration::from_secs(20)).build().expect("client")
    }

    async fn enter(self: &Arc<Self>, i: usize, path: &str, body: Value) -> Page {
        let from = format!("10.0.{}.{}", random() % 250, random() % 250);
        let r =
            self.anyone().post(format!("{}/api{path}", self.url(i))).header("x-forwarded-for", from).json(&body).send().await.expect(path);
        assert_eq!(r.status(), 200, "{path}: {}", r.text().await.unwrap_or_default());
        let secret = r.json::<Value>().await.expect("json")["token"].as_str().expect("token").to_owned();
        Page::open(self.clone(), i, secret).await
    }
    pub async fn sign_in(self: &Arc<Self>, name: &str, i: usize) -> Page {
        self.sign_in_with(name, &self.password, i).await
    }
    pub async fn sign_in_with(self: &Arc<Self>, name: &str, password: &str, i: usize) -> Page {
        self.enter(i, "/login", json!({"username": name, "password": password})).await
    }
    pub async fn boss(self: &Arc<Self>) -> Page {
        self.sign_in("boss", 0).await
    }
    /// A new user, invited by `by`, on gateway `i`.
    pub async fn newcomer(self: &Arc<Self>, by: &Page, name: &str, i: usize) -> Page {
        let code = by.post("/invites", json!({})).await["code"].as_str().expect("code").to_owned();
        self.enter(i, &format!("/join/{code}"), json!({"username": name, "display_name": name, "password": self.password})).await
    }

    pub async fn number(&self, sql: &'static str, id: &str) -> i64 {
        sqlx::query_scalar(sql).bind(id).fetch_one(&self.db).await.expect(sql)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.kill(0);
        self.kill(1);
        let (url, sql) = (format!("{}/fan", self.base), format!("DROP DATABASE IF EXISTS {} WITH (FORCE)", self.name));
        let dropping = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
            runtime.block_on(async {
                let mut admin = PgConnection::connect(&url).await?;
                sqlx::query(AssertSqlSafe(sql)).execute(&mut admin).await.map(drop)
            })
        });
        let _ = dropping.join();
        let log = fs::read_to_string(self.folder.join("log.txt")).unwrap_or_default();
        let _ = fs::remove_dir_all(&self.folder);
        let lines: Vec<&str> = log.lines().collect();
        if std::thread::panicking() {
            eprintln!("---- the gateways said\n{}", lines[lines.len().saturating_sub(40)..].join("\n"));
        } else if !self.noisy.load(SeqCst) {
            let errors: Vec<&str> = lines.into_iter().filter(|l| l.contains("ERROR") || l.contains("panicked")).collect();
            assert!(errors.is_empty(), "errors in the log of the gateways:\n{}", errors.join("\n"));
        }
    }
}
