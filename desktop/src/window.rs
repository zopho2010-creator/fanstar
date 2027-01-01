//! The window and the sign beside the clock. The window is only there while somebody uses it; `fan-host` works without it.
use std::{
    cell::{Cell, RefCell},
    env, fs,
    process::{Child, Command},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use serde_json::{Value, json};
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    window::{Icon, Theme, Window, WindowBuilder},
};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, http::Response};

use crate::{
    address,
    computer::{Computer, State},
    local::{ORIGIN, PAGE, Stage},
    server::Server,
    system::{self, Alone},
};

/// Our own page, as WebView2 is asked for it.
const START: &str = "fan://localhost/";
/// Made from the logo: red, green, blue and how solid, for every point.
const SMALL: &[u8] = include_bytes!("../icon/32.rgba");
const LARGE: &[u8] = include_bytes!("../icon/64.rgba");
/// So often it is looked whether anything about this computer has changed.
const LOOK: Duration = Duration::from_secs(3);
/// A window nobody has opened for so long gives its memory back.
const FORGET: Duration = Duration::from_secs(10 * 60);

enum Said {
    /// Another start, or a click beside the clock.
    Show,
    Quit,
    /// A page of ours or of the server. The address of the page comes with it.
    Page(String, Value),
    /// `fan-host pair`, and which of them.
    Pairing(u32, Value),
}

struct Sign {
    _icon: TrayIcon,
    state: MenuItem,
    tasks: MenuItem,
}

struct View {
    web: WebView,
    window: Window,
    /// Whether the pages of the server are shown, not ours.
    there: Rc<Cell<bool>>,
}

struct Client {
    computer: Computer,
    /// Whether this computer is the server as well.
    home: Server,
    stage: Stage,
    /// The one of this stage, for the window to know which addresses are its own.
    server: Rc<RefCell<Option<String>>>,
    /// `fan-host pair`, while this computer is being added.
    pairing: Option<Child>,
    /// Counts them: what an earlier one still says is not listened to.
    turn: u32,
    /// What it has said so far, for the page.
    code: Option<String>,
    wrong: &'static str,
    view: Option<View>,
    hidden: Option<Instant>,
    context: WebContext,
    proxy: EventLoopProxy<Said>,
    sign: Option<Sign>,
    shown: Option<State>,
    /// Whether the server here was running, as the sign says it.
    home_shown: Option<bool>,
    /// The page of an invitation that was typed instead of an address.
    invited: Option<String>,
    /// The page knows which computer this is.
    known: Option<String>,
    /// When the program file was written: later there may be a newer one in its place.
    born: Option<SystemTime>,
}

fn born() -> Option<SystemTime> {
    env::current_exe().and_then(fs::metadata).and_then(|m| m.modified()).ok()
}

pub fn run(computer: Computer, home: Server, alone: Alone, open: bool) {
    let events: EventLoop<Said> = EventLoopBuilder::with_user_event().build();
    let send = |proxy: &EventLoopProxy<Said>, said: Said| drop(proxy.send_event(said));
    let proxy = events.create_proxy();
    alone.listen(move || send(&proxy, Said::Show));
    let proxy = events.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| match e.id.0.as_str() {
        "open" => send(&proxy, Said::Show),
        "quit" => send(&proxy, Said::Quit),
        _ => {}
    })));
    let proxy = events.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            send(&proxy, Said::Show);
        }
    }));

    let context = WebContext::new(Some(computer.data.join("web")));
    let mut client = Client {
        stage: Stage::Choose,
        server: Rc::default(),
        pairing: None,
        turn: 0,
        code: None,
        wrong: "",
        view: None,
        hidden: None,
        context,
        proxy: events.create_proxy(),
        sign: None,
        shown: None,
        home_shown: None,
        invited: None,
        known: None,
        born: born(),
        computer,
        home,
    };
    events.run(move |event, target, flow| {
        let _ = &alone; // as long as this program runs
        match event {
            Event::NewEvents(StartCause::Init) => {
                client.sign = sign();
                client.begin();
                if open {
                    client.open(target);
                }
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => client.look(flow),
            Event::UserEvent(Said::Show) => client.open(target),
            Event::UserEvent(Said::Quit) => {
                if client.may_quit() {
                    client.stop_pairing();
                    client.computer.rest();
                    if client.serves() {
                        client.view = None; // it takes a few seconds to write everything
                        client.home.rest(false);
                    }
                    *flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(Said::Page(from, what)) => client.page(&from, &what),
            Event::UserEvent(Said::Pairing(turn, what)) if turn == client.turn => client.paired(&what),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => client.close(flow),
            _ => {}
        }
        if !matches!(*flow, ControlFlow::Exit | ControlFlow::ExitWithCode(_))
            && !matches!(*flow, ControlFlow::WaitUntil(at) if at > Instant::now())
        {
            // While somebody watches the server being made, the figures move.
            let next = if matches!(client.stage, Stage::Making { .. }) { Duration::from_millis(400) } else { LOOK };
            *flow = ControlFlow::WaitUntil(Instant::now() + next);
        }
    });
}

fn sign() -> Option<Sign> {
    let state = MenuItem::with_id("state", "正在连接", false, None);
    let open = MenuItem::with_id("open", "打开繁星", true, None);
    let tasks = MenuItem::with_id("tasks", "没有正在运行的任务", false, None);
    let quit = MenuItem::with_id("quit", "退出", true, None);
    let menu = Menu::with_items(&[&state, &open, &tasks, &PredefinedMenuItem::separator(), &quit]).ok()?;
    let icon = tray_icon::Icon::from_rgba(SMALL.to_vec(), 32, 32).ok()?;
    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("繁星")
        .with_icon(icon)
        .build()
        .ok()?;
    Some(Sign { _icon: icon, state, tasks })
}

impl Client {
    // ---- the server, and whose computer this is

    fn begin(&mut self) {
        if self.computer.is_paired() {
            self.computer.work();
        }
        if self.home.is_here() {
            self.make();
            return;
        }
        match self.computer.server.clone() {
            Some(server) => self.show(server),
            None => self.set(Stage::Choose),
        }
    }
    /// This computer is the server, or becomes it now.
    fn make(&mut self) {
        let said = if self.home.work() {
            self.home.state()
        } else {
            json!({"at": "failed", "wrong": "服务器程序不完整，请重新安装"})
        };
        self.made(said);
    }
    fn made(&mut self, said: Value) {
        if said["at"] == "ready"
            && let Some(server) = self.home.address()
        {
            self.show(server);
            return;
        }
        if !matches!(&self.stage, Stage::Making { said: before } if *before == said) {
            self.set(Stage::Making { said });
        }
    }
    fn show(&mut self, server: String) {
        self.computer.choose(&server);
        self.set(Stage::Here { server });
    }
    fn stop_pairing(&mut self) {
        self.turn += 1;
        self.code = None;
        if let Some(mut child) = self.pairing.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    /// Whoever is signed in on the page wants this computer. The page gets a code and hands it to the server as them.
    fn pair(&mut self) {
        self.wrong = "";
        if self.pairing.is_none()
            && !self.computer.is_paired()
            && let Some(server) = self.stage.server().map(str::to_owned)
        {
            self.turn += 1;
            let (proxy, turn) = (self.proxy.clone(), self.turn);
            self.pairing = self.computer.pair(&server, move |said| drop(proxy.send_event(Said::Pairing(turn, said))));
            if self.pairing.is_none() {
                self.wrong = "电脑端程序不完整，请重新安装";
            }
        }
        self.tell_page();
    }
    fn paired(&mut self, said: &Value) {
        if let Some(code) = said["code"].as_str() {
            (self.code, self.wrong) = (Some(code.into()), "");
        } else if said["paired"] == true {
            self.code = None;
            self.computer.work();
        } else if said["refused"].is_string() {
            self.wrong = "操作过于频繁，请稍后重试";
        } else if said["offline"].is_string() {
            self.wrong = "无法连接服务器，请稍后重试";
        } else if said.is_null() {
            (self.pairing, self.code) = (None, None);
            if !self.computer.is_paired() {
                self.wrong = "未能添加，请重试";
            }
        }
        self.tell_page();
    }
    /// The page asks for it once it is there, and hears of every change.
    fn tell_page(&self) {
        if let Some(view) = self.view.as_ref().filter(|v| v.there.get()) {
            let now = json!({"name": Computer::name(), "paired": self.computer.is_paired(), "id": self.computer.id(), "code": self.code, "wrong": self.wrong});
            let _ = view.web.evaluate_script(&format!("window.fanComputer?.({now})"));
        }
    }

    fn set(&mut self, stage: Stage) {
        *self.server.borrow_mut() = stage.server().map(str::to_owned);
        self.stage = stage;
        self.show_stage();
    }
    fn show_stage(&self) {
        if let Some(view) = self.view.as_ref().filter(|v| !v.there.get()) {
            let _ = view.web.evaluate_script(&format!("window.stage?.({})", self.stage.told(!self.computer.is_paired())));
        }
    }

    // ---- what the pages say

    fn page(&mut self, from: &str, what: &Value) {
        let Some(view) = &self.view else { return };
        let (ours, does) = (is_of(from, ORIGIN), what["do"].as_str().unwrap_or_default());
        if !ours && !self.stage.server().is_some_and(|s| is_of(from, s)) {
            return;
        }
        match does {
            "look" => view.window.set_theme(Some(if what["dark"] == true { Theme::Dark } else { Theme::Light })),
            // Our own page.
            "hello" if ours => {
                view.there.set(false);
                self.show_stage();
            }
            "address" if ours => match address::from_person(what["text"].as_str().unwrap_or_default()) {
                Some(server) => {
                    self.invited = address::invitation(what["text"].as_str().unwrap_or_default());
                    self.show(server);
                }
                None => self.set(Stage::Ask { wrong: "网址无效，请检查后重试" }),
            },
            "there" if ours => {
                if let Some(server) = self.stage.server() {
                    // The first account is made by whoever sits here.
                    let first =
                        self.home.is_here().then(|| self.home.state()["setup"].as_str().map(|key| format!("setup#{key}"))).flatten();
                    let page = first.or_else(|| self.invited.take()).unwrap_or_default();
                    self.visit(&format!("{server}/{page}"));
                }
            }
            "join" if ours => self.set(Stage::Ask { wrong: "" }),
            "serve" if ours && !self.computer.is_paired() => self.make(),
            "stop" if ours && matches!(self.stage, Stage::Making { .. }) => {
                self.home.rest(true);
                self.set(Stage::Choose);
            }
            // The pages of the server.
            "computer" => self.tell_page(),
            "connect" => self.pair(),
            "enlarge" => self.enlarge(),
            // From either. One that belongs to somebody stays where it is, and so does the server itself.
            "other" if !self.computer.is_paired() && !self.home.is_here() => {
                self.stop_pairing();
                self.set(Stage::Choose);
                if let Some(view) = self.view.as_ref().filter(|_| !ours) {
                    let _ = view.web.load_url(START);
                }
            }
            _ => {}
        }
    }
    fn visit(&self, url: &str) {
        let Some(view) = &self.view else { return };
        view.there.set(true);
        let _ = view.web.load_url(url);
        if !url.contains("/setup#") {
            self.enlarge();
        }
    }
    fn enlarge(&self) {
        let Some(view) = &self.view else { return };
        let small = view.window.inner_size().to_logical::<f64>(view.window.scale_factor()).width < 700.0;
        if small && !view.window.is_maximized() {
            view.window.set_resizable(true);
            view.window.set_maximizable(true);
            place(&view.window, self.computer.data.join("window.json"));
        }
    }

    // ---- the window

    fn open(&mut self, target: &EventLoopWindowTarget<Said>) {
        self.hidden = None;
        if self.view.is_none() {
            self.view = match self.view(target) {
                Ok(view) => Some(view),
                Err(why) => {
                    system::tell(&format!("无法显示窗口。请安装或修复 Microsoft Edge WebView2 后重试。\n\n{why}"));
                    system::open_page("https://developer.microsoft.com/microsoft-edge/webview2/");
                    None
                }
            };
        }
        if let Some(view) = &self.view {
            view.window.set_visible(true);
            view.window.set_minimized(false);
            view.window.set_focus();
        }
    }

    fn view(&mut self, target: &EventLoopWindowTarget<Said>) -> Result<View, String> {
        let text = |e: &dyn std::fmt::Display| e.to_string();
        let first = !matches!(self.stage, Stage::Here { .. }) || self.home.state()["setup"].is_string();
        let icon = Icon::from_rgba(LARGE.to_vec(), 64, 64).ok();
        let builder = WindowBuilder::new().with_title("繁星").with_window_icon(icon).with_visible(false);
        let builder = if first {
            builder.with_inner_size(LogicalSize::new(480.0, 600.0)).with_resizable(false).with_maximizable(false)
        } else {
            builder.with_min_inner_size(LogicalSize::new(360.0, 480.0))
        };
        let window = builder.build(target).map_err(|e| text(&e))?;
        if first {
            centre(&window, window.outer_size());
        } else {
            place(&window, self.computer.data.join("window.json"));
        }

        let there = Rc::new(Cell::new(false));
        let proxy = self.proxy.clone();
        let web = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_custom_protocol("fan".into(), |_, _| {
                Response::builder().header("content-type", "text/html; charset=utf-8").body(PAGE.as_bytes().into()).unwrap_or_default()
            })
            .with_url(START)
            .with_ipc_handler(move |said| {
                if let Ok(what) = serde_json::from_str(said.body()) {
                    let _ = proxy.send_event(Said::Page(said.uri().to_string(), what));
                }
            })
            // This window shows the server and nothing else.
            .with_navigation_handler({
                let server = self.server.clone();
                move |url| {
                    let ours = is_of(&url, ORIGIN)
                        || server.borrow().as_ref().is_some_and(|s| is_of(&url, s))
                        || ["about:", "blob:", "data:"].iter().any(|s| url.starts_with(s));
                    if !ours {
                        system::open_page(&url);
                    }
                    ours
                }
            })
            .with_new_window_req_handler({
                let server = self.server.clone();
                move |url, _| {
                    if server.borrow().as_ref().is_some_and(|s| is_of(&url, s)) || url.starts_with("blob:") {
                        return NewWindowResponse::Allow;
                    }
                    system::open_page(&url);
                    NewWindowResponse::Deny
                }
            })
            .with_browser_accelerator_keys(cfg!(debug_assertions))
            .with_devtools(cfg!(debug_assertions))
            .build(&window)
            .map_err(|e| text(&e))?;
        Ok(View { web, window, there })
    }

    /// Whether this computer is the server, or is becoming it.
    fn serves(&self) -> bool {
        matches!(self.stage, Stage::Making { .. }) || self.home.is_here()
    }
    /// Whether there is anything to do without a window.
    fn works(&self) -> bool {
        self.computer.is_paired() || self.serves()
    }
    /// Closing it leaves the work going on. As long as this computer belongs to nobody there is none.
    fn close(&mut self, flow: &mut ControlFlow) {
        if !self.works() {
            self.stop_pairing();
            *flow = ControlFlow::Exit;
            return;
        }
        if let Some(view) = &self.view {
            keep(&view.window, self.computer.data.join("window.json"));
            view.window.set_visible(false);
            self.hidden = Some(Instant::now());
        }
    }

    // ---- beside the clock

    fn look(&mut self, flow: &mut ControlFlow) {
        let (state, home) = (self.computer.state(), self.serves());
        if home {
            self.home.work();
            if matches!(self.stage, Stage::Making { .. }) {
                self.make();
            }
        }
        // Removed on another device. Whoever is looking stays signed in and may add it again; in the background there is nothing left to do.
        if self.shown.is_some_and(|before| before.paired) && !state.paired {
            self.computer.rest();
            if !home && (self.view.is_none() || self.hidden.is_some()) {
                *flow = ControlFlow::Exit;
                return;
            }
        }
        if self.hidden.is_some_and(|since| since.elapsed() > FORGET) {
            (self.view, self.hidden) = (None, None);
        }
        // A newer version lies in its place: it takes over while nobody looks.
        if self.view.is_none() && self.works() && self.born.is_some() && born().is_some_and(|b| Some(b) != self.born) {
            let again = env::current_exe().and_then(|program| {
                Command::new(program).args(env::args().skip(1).filter(|a| a != "--tray")).arg("--tray").env("FAN_AGAIN", "1").spawn()
            });
            if again.is_ok() {
                *flow = ControlFlow::Exit;
                return;
            }
        }
        let id = self.computer.id();
        if self.shown.map(|before| before.paired) != Some(state.paired) || self.known != id {
            self.known = id;
            self.tell_page();
        }
        let runs = home.then(|| self.home.state()["at"] == "ready");
        if (self.shown, self.home_shown) != (Some(state), runs)
            && let Some(sign) = &self.sign
        {
            sign.state.set_text(if let Some(runs) = runs {
                if runs { "服务器运行中" } else { "服务器正在启动" }
            } else if !state.paired {
                "这台电脑未添加"
            } else if state.connected {
                "这台电脑已连接"
            } else {
                "正在连接服务器"
            });
            sign.tasks.set_text(if state.tasks > 0 {
                format!("正在运行 {} 个任务", state.tasks)
            } else {
                "没有正在运行的任务".into()
            });
            (self.shown, self.home_shown) = (Some(state), runs);
        }
    }
    fn may_quit(&self) -> bool {
        let tasks = self.computer.state().tasks;
        if self.serves() {
            return system::ask("退出并停止服务器？\n\n退出后，所有人都无法使用这个繁星，直到再次打开。");
        }
        tasks == 0 || system::ask(&format!("有 {tasks} 个任务正在运行，退出后会停止。\n\n退出后，这台电脑上的 Bot 将离线。"))
    }
}

/// Whether an address belongs to a site: `https://fan.example.com.evil` does not belong to `https://fan.example.com`.
fn is_of(url: &str, origin: &str) -> bool {
    url.strip_prefix(origin).is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

fn centre(window: &Window, size: PhysicalSize<u32>) {
    if let Some(screen) = window.current_monitor() {
        let (at, all) = (screen.position(), screen.size());
        let middle = |start: i32, all: u32, part: u32| start + (all.saturating_sub(part) / 2) as i32;
        window.set_outer_position(PhysicalPosition::new(middle(at.x, all.width, size.width), middle(at.y, all.height, size.height)));
    }
}
/// As large as it was left, and never larger than the screen it is on now.
fn place(window: &Window, file: std::path::PathBuf) {
    let kept: Value = fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let scale = window.scale_factor();
    let of = |name: &str, usual: f64| kept[name].as_f64().unwrap_or(usual);
    let mut size = LogicalSize::new(of("width", 1280.0).max(360.0), of("height", 820.0).max(480.0)).to_physical::<u32>(scale);
    if let Some(screen) = window.current_monitor() {
        size = PhysicalSize::new(size.width.min(screen.size().width * 95 / 100), size.height.min(screen.size().height * 88 / 100));
    }
    window.set_min_inner_size(Some(LogicalSize::new(360.0, 480.0)));
    window.set_inner_size(size);
    centre(window, size);
    window.set_maximized(kept["maximized"] == true);
}
fn keep(window: &Window, file: std::path::PathBuf) {
    if window.is_minimized() {
        return;
    }
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let mut kept: Value = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    kept["maximized"] = json!(window.is_maximized());
    if !window.is_maximized() {
        (kept["width"], kept["height"]) = (json!(size.width), json!(size.height));
    }
    let _ = fs::write(file, kept.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_site_itself_counts() {
        for ours in [ORIGIN.to_owned(), format!("{ORIGIN}/"), format!("{ORIGIN}?x")] {
            assert!(is_of(&ours, ORIGIN));
        }
        for other in ["http://fan.localhost.evil.example/", "http://fan.localhost:81/", "https://fan.localhost/"] {
            assert!(!is_of(other, ORIGIN), "{other}");
        }
    }
}
