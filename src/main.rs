#![windows_subsystem = "windows"]
use std::{fs, io::Write, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebView, WebViewBuilder};

const HELP: &str = "url bar: an address, or words to search
commands: back forward reload home newtab tab <n> close bm bms history settings downloads help exit
keys: ctrl+l url, ctrl+t new tab, ctrl+w close tab";

// Runs in every page: keyboard shortcuts, and the terminal look for search results.
const PAGE_JS: &str = r##"
(() => {
  const post = window.ipc.postMessage.bind(window.ipc), token = 'TOKEN';
  addEventListener('keydown', e => {
    const c = e.ctrlKey && { l: 'focus', t: 'newtab', w: 'close' }[e.key.toLowerCase()];
    if (c && e.isTrusted) { e.preventDefault(); post(token + c); }
  }, true);
  if (location.host !== 'html.duckduckgo.com') return;
  addEventListener('DOMContentLoaded', () => {
    const found = [...document.querySelectorAll('.result')].filter(r => r.querySelector('.result__a'));
    if (!found.length) return;
    const q = document.querySelector('input[name=q]')?.value || '';
    const add = (tag, text, css) => { const e = document.createElement(tag); e.textContent = text; e.style.cssText = css; return e; };
    const page = add('div', '', 'max-width:900px;padding:16px;white-space:pre-wrap');
    page.append(add('div', '$ search "' + q + '"\n' + '.-'.repeat(30) + '\n', 'color:#fff'));
    found.forEach((r, n) => {
      const a = r.querySelector('.result__a');
      const link = add('a', '[' + (n + 1) + '] ' + a.textContent.trim(), 'color:#fff');
      link.href = a.href;
      const site = r.querySelector('.result__url')?.textContent.trim() || '';
      const info = r.querySelector('.result__snippet')?.textContent.trim() || '';
      page.append(link, add('div', ' :  ' + site + '\n :  ' + info + '\n', ''));
    });
    document.head.querySelectorAll('style,link[rel=stylesheet]').forEach(e => e.remove());
    document.body.replaceChildren(page);
    document.body.style.cssText = 'margin:0;background:#0c1014;color:#9fe8a8;font:15px Consolas,monospace';
  });
})();
"##;

enum Msg { Command(String), Title(u32, String), Loaded(String), Loading, Notice(String) }

struct Tab { id: u32, title: String, view: WebView }

struct App {
    proxy: EventLoopProxy<Msg>,
    token: String,
    bar: Option<WebView>,
    tabs: Vec<Tab>,
    window: Option<Window>,
    active: usize,
    next: u32,
    color: String,
    engine: String,
}

const COLORS: [(&str, &str); 3] = [("green", "#9fe8a8"), ("amber", "#ffc864"), ("white", "#e6edf3")];
const ENGINES: [(&str, &str); 3] = [
    ("duckduckgo", "https://html.duckduckgo.com/html/?q="),
    ("brave", "https://search.brave.com/search?q="),
    ("startpage", "https://www.startpage.com/do/search?q="),
];
fn pick(list: &[(&str, &'static str)], name: &str) -> &'static str {
    list.iter().find(|(n, _)| *n == name).unwrap_or(&list[0]).1
}

fn js(text: &str) -> String {
    let body: String = text.chars().map(|c| format!("\\u{{{:x}}}", c as u32)).collect();
    format!("'{body}'")
}
fn file(name: &str) -> PathBuf {
    std::env::current_exe().unwrap().with_file_name(name)
}
fn append(name: &str, line: &str) -> std::io::Result<()> {
    writeln!(fs::OpenOptions::new().create(true).append(true).open(file(name))?, "{line}")
}
fn rects(w: &Window) -> (Rect, Rect) {
    let s = w.inner_size();
    let bar = ((92.0 * w.scale_factor()) as u32).min(s.height / 2);
    let rect = |y: u32, h: u32| Rect { position: PhysicalPosition::new(0, y as i32).into(), size: PhysicalSize::new(s.width, h).into() };
    (rect(0, bar), rect(bar, s.height - bar))
}
fn search_url(input: &str, engine: &str) -> String {
    if input.starts_with("http://") || input.starts_with("https://") { return input.into(); }
    if !input.contains(' ') && input.contains('.') { return format!("https://{input}"); }
    let q: String = input.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("{}{q}", pick(&ENGINES, engine))
}

impl App {
    fn themed(&self, html: &str) -> String {
        html.replace("#9fe8a8", pick(&COLORS, &self.color))
    }
    fn settings(&self) {
        let button = |command: String, label: &str, on: bool| format!("<a href='#' data-c='{command}'>[{}{label} ]</a>  ", if on { "*" } else { " " });
        let colors: String = COLORS.iter().map(|(n, _)| button(format!("color {n}"), n, *n == self.color)).collect();
        let engines: String = ENGINES.iter().map(|(n, _)| button(format!("engine {n}"), n, *n == self.engine)).collect();
        let clear = button("clearhistory".into(), "clear history", false);
        let html = format!("<meta charset='utf-8'><title>settings</title><style>body{{background:#0c1014;color:#9fe8a8;font:16px Consolas,monospace;padding:16px}}a{{color:#fff}}</style><pre>.:[ settings ]:.\n.-.-.-.-.-.-.-.-.-.-.-.-.-.-\n\ntext color\n  {colors}\n\nsearch engine\n  {engines}\n\ndata\n  {clear}</pre><script>document.querySelectorAll('a').forEach(a=>a.onclick=e=>{{e.preventDefault();window.ipc.postMessage('{}'+a.dataset.c)}})</script>", self.token);
        let _ = self.tabs[self.active].view.load_html(&self.themed(&html));
    }
    fn save(&mut self) {
        let _ = fs::write(file("settings.txt"), format!("{}\n{}", self.color, self.engine));
        self.settings();
    }
    fn new_tab(&mut self) {
        let Some(window) = &self.window else { return };
        self.next += 1;
        let id = self.next;
        let (ipc, title, load, popup) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
        let token = self.token.clone();
        let (started, finished) = (self.proxy.clone(), self.proxy.clone());
        let view = WebViewBuilder::new()
            .with_bounds(rects(window).1)
            .with_html(self.themed(include_str!("start.html")))
            .with_initialization_script(self.themed(&PAGE_JS.replace("TOKEN", &self.token)))
            .with_ipc_handler(move |r: wry::http::Request<String>| {
                if let Some(c) = r.body().strip_prefix(&token) { let _ = ipc.send_event(Msg::Command(c.into())); }
            })
            .with_document_title_changed_handler(move |t| { let _ = title.send_event(Msg::Title(id, t)); })
            .with_on_page_load_handler(move |event, url| {
                let _ = load.send_event(match event { PageLoadEvent::Started => Msg::Loading, PageLoadEvent::Finished => Msg::Loaded(url) });
            })
            .with_new_window_req_handler(move |url, _| {
                if url.starts_with("http") { let _ = popup.send_event(Msg::Command(format!("popup {url}"))); }
                NewWindowResponse::Deny
            })
            .with_download_started_handler(move |_, path| {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let _ = started.send_event(Msg::Notice(format!("downloading {name} ......")));
                true
            })
            .with_download_completed_handler(move |_, _, ok| {
                let text = if ok { "download done, type downloads to open the folder" } else { "download failed" };
                let _ = finished.send_event(Msg::Notice(text.into()));
            })
            .build_as_child(window)
            .expect("WebView2");
        self.tabs.push(Tab { id, title: "new tab".into(), view });
        self.switch(self.tabs.len() - 1);
    }
    fn switch(&mut self, n: usize) {
        self.active = n;
        for (i, t) in self.tabs.iter().enumerate() { let _ = t.view.set_visible(i == n); }
    }
    fn status(&self, msg: &str) {
        let (Some(bar), Some(tab)) = (&self.bar, self.tabs.get(self.active)) else { return };
        let names: Vec<String> = self.tabs.iter().map(|t| js(&t.title)).collect();
        let url = tab.view.url().ok().filter(|u| u.starts_with("http")).unwrap_or_default();
        let _ = bar.evaluate_script(&format!("document.body.style.color='{}'", pick(&COLORS, &self.color)));
        let _ = bar.evaluate_script(&format!("render([{}],{},{},{})", names.join(","), self.active, js(&url), js(msg)));
    }
    fn show(&self, title: &str, text: &str) {
        let safe = text.replace('&', "&amp;").replace('<', "&lt;");
        let line = "-".repeat(60);
        let _ = self.tabs[self.active].view.load_html(&self.themed(&format!("<meta charset='utf-8'><title>{title}</title><body style='background:#0c1014;color:#9fe8a8;font:15px Consolas,monospace'><pre>+{line}+\n  {title}\n+{line}+\n\n{safe}</pre>")));
    }
    fn open(&self, input: &str) {
        let _ = self.tabs[self.active].view.load_url(&search_url(input, &self.engine));
    }
    fn command(&mut self, el: &ActiveEventLoop, line: &str) {
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        let view = &self.tabs[self.active].view;
        let mut msg = "ready";
        match (cmd, arg) {
            ("settings", "") => self.settings(),
            ("color", c) if COLORS.iter().any(|(n, _)| *n == c) => { self.color = c.into(); self.save(); }
            ("engine", e) if ENGINES.iter().any(|(n, _)| *n == e) => { self.engine = e.into(); self.save(); }
            ("clearhistory", "") => { let _ = fs::remove_file(file("history.txt")); msg = "history cleared"; }
            ("exit", "") => el.exit(),
            ("downloads", "") => if let Some(home) = std::env::var_os("USERPROFILE") {
                let _ = std::process::Command::new("explorer").arg(PathBuf::from(home).join("Downloads")).spawn();
            },
            ("help", "") => self.show("help", HELP),
            ("home", "") => { let _ = view.load_html(&self.themed(include_str!("start.html"))); }
            ("back", "") => { let _ = view.evaluate_script("history.back()"); }
            ("forward", "") => { let _ = view.evaluate_script("history.forward()"); }
            ("reload", "") => { let _ = view.reload(); }
            ("newtab", "") => self.new_tab(),
            ("popup", url) => { self.new_tab(); self.open(url); }
            ("focus", "") => if let Some(bar) = &self.bar {
                let _ = bar.focus();
                let _ = bar.evaluate_script("i.blur();i.focus()");
            },
            ("tab", n) => match n.parse::<usize>() {
                Ok(n) if n >= 1 && n <= self.tabs.len() => self.switch(n - 1),
                _ => msg = "no such tab",
            },
            ("close", n) => {
                let now = self.active;
                let i = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).unwrap_or(now);
                if self.tabs.len() == 1 { msg = "last tab, type exit to quit"; }
                else if i < self.tabs.len() {
                    self.tabs.remove(i);
                    self.switch(if i < now { now - 1 } else { now.min(self.tabs.len() - 1) });
                }
            }
            ("bm", "") => msg = match view.url() {
                Ok(u) if u.starts_with("http") && append("bookmarks.txt", &u).is_ok() => "bookmark saved",
                _ => "could not save",
            },
            ("bms", "") => self.show("bookmarks", &fs::read_to_string(file("bookmarks.txt")).unwrap_or("no bookmarks yet".into())),
            ("history", "") => {
                let h = fs::read_to_string(file("history.txt")).unwrap_or_default();
                let mut last: Vec<&str> = h.lines().rev().take(20).collect();
                last.reverse();
                self.show("history", &last.join("\n"));
            }
            ("open", a) if !a.is_empty() => self.open(a.trim()),
            _ => self.open(line),
        }
        self.status(msg);
    }
}

impl ApplicationHandler<Msg> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() { return; }
        let window = el.create_window(Window::default_attributes().with_title("termweb")).expect("window");
        let (ipc, load) = (self.proxy.clone(), self.proxy.clone());
        self.bar = Some(WebViewBuilder::new()
            .with_bounds(rects(&window).0)
            .with_html(include_str!("bar.html"))
            .with_ipc_handler(move |r: wry::http::Request<String>| { let _ = ipc.send_event(Msg::Command(r.body().clone())); })
            .with_on_page_load_handler(move |_, _| { let _ = load.send_event(Msg::Loaded(String::new())); })
            .build_as_child(&window)
            .expect("WebView2"));
        self.window = Some(window);
        self.new_tab();
    }
    fn user_event(&mut self, el: &ActiveEventLoop, msg: Msg) {
        match msg {
            Msg::Command(c) => self.command(el, &c),
            Msg::Title(id, title) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) { t.title = title; }
                self.status("ready");
            }
            Msg::Loading => self.status("loading ......"),
            Msg::Notice(text) => self.status(&text),
            Msg::Loaded(url) => {
                if url.starts_with("http") { let _ = append("history.txt", &url); }
                self.status("done");
            }
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(_) => if let (Some(w), Some(bar)) = (&self.window, &self.bar) {
                let (top, rest) = rects(w);
                let _ = bar.set_bounds(top);
                for t in &self.tabs { let _ = t.view.set_bounds(rest); }
            },
            _ => {}
        }
    }
}

fn main() {
    // Keep WebView2 data in the user folder, so any install location works.
    if let Some(dir) = std::env::var_os("LOCALAPPDATA") { std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", PathBuf::from(dir).join("termweb")); }
    let event_loop = EventLoop::<Msg>::with_user_event().build().expect("event loop");
    let token = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0).to_string();
    let saved = fs::read_to_string(file("settings.txt")).unwrap_or_default();
    let mut lines = saved.lines();
    let color = lines.next().unwrap_or("green").to_string();
    let engine = lines.next().unwrap_or("duckduckgo").to_string();
    let mut app = App { color, engine, proxy: event_loop.create_proxy(), token, bar: None, tabs: Vec::new(), window: None, active: 0, next: 0 };
    event_loop.run_app(&mut app).expect("run");
}
