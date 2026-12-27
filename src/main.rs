#![windows_subsystem = "windows"]
use std::{cell::{Cell, RefCell}, fs, io::Write, path::PathBuf, rc::Rc};
use euclid::{Point2D, Rect, Scale, Size2D};
use servo::*;
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WKey, ModifiersState, NamedKey as WNamed};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowId};

const BAR: f64 = 92.0;
const HELP: &str = "url bar: an address, or words to search
commands: back forward reload home newtab tab <n> close bm bms history help exit
keys: ctrl+l url, ctrl+t new tab, ctrl+w close tab, esc url";

fn js(text: &str) -> String {
    let body: String = text.chars().map(|c| format!("\\u{{{:x}}}", c as u32)).collect();
    format!("'{body}'")
}
fn data_url(html: &str) -> Url {
    let body: String = html.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    Url::parse(&format!("data:text/html;charset=utf-8,{body}")).unwrap()
}
fn file(name: &str) -> PathBuf {
    std::env::current_exe().unwrap().with_file_name(name)
}
fn append(name: &str, line: &str) -> std::io::Result<()> {
    writeln!(fs::OpenOptions::new().create(true).append(true).open(file(name))?, "{line}")
}
fn sizes(s: PhysicalSize<u32>, scale: f64) -> (PhysicalSize<u32>, PhysicalSize<u32>) {
    let w = s.width.max(1);
    let bar = ((BAR * scale) as u32).min(s.height / 2).max(1);
    (PhysicalSize::new(w, s.height.saturating_sub(bar).max(1)), PhysicalSize::new(w, bar))
}

struct State {
    window: Window,
    servo: Servo,
    parent: Rc<WindowRenderingContext>,
    page: Rc<OffscreenRenderingContext>,
    bar: Rc<OffscreenRenderingContext>,
    prompt: RefCell<Option<WebView>>,
    tabs: RefCell<Vec<WebView>>,
    active: Cell<usize>,
    typing: Cell<bool>,
    quit: Cell<bool>,
}

impl State {
    fn view(self: &Rc<Self>, ctx: Rc<OffscreenRenderingContext>, url: Url) -> WebView {
        WebViewBuilder::new(&self.servo, ctx)
            .url(url)
            .hidpi_scale_factor(Scale::new(self.window.scale_factor() as f32))
            .delegate(self.clone())
            .build()
    }
    fn tab(&self) -> WebView { self.tabs.borrow()[self.active.get()].clone() }
    fn prompt(&self) -> WebView { self.prompt.borrow().clone().unwrap() }
    fn focus(&self, typing: bool) {
        self.typing.set(typing);
        self.prompt().set_focused(typing);
        self.tab().set_focused(!typing);
    }
    fn switch(&self, n: usize) {
        self.tab().hide();
        self.active.set(n);
        self.tab().show();
        self.status("ready");
        self.window.request_redraw();
    }
    fn status(&self, msg: &str) {
        let Some(prompt) = self.prompt.borrow().clone() else { return };
        let tabs = self.tabs.borrow();
        let Some(tab) = tabs.get(self.active.get()) else { return };
        let names: Vec<String> = tabs.iter().map(|t| js(&t.page_title().unwrap_or("new tab".into()))).collect();
        let url = tab.url().filter(|u| u.scheme() != "data").map(String::from).unwrap_or_default();
        let script = format!("render([{}],{},{},{})", names.join(","), self.active.get(), js(&url), js(msg));
        prompt.evaluate_javascript(script, |_| {});
    }
    /// Shows a text listing as a page in the current tab.
    fn show(&self, title: &str, text: &str) {
        let safe = text.replace('&', "&amp;").replace('<', "&lt;");
        let line = "-".repeat(60);
        self.tab().load(data_url(&format!("<title>{title}</title><body style='background:#0c1014;color:#9fe8a8;font:15px Consolas,monospace'><pre>+{line}+\n  {title}\n+{line}+\n\n{safe}</pre>")));
    }
    fn open(&self, input: &str) {
        let looks_like_site = !input.contains(' ') && input.contains('.');
        let url = if input.contains("://") { Url::parse(input) }
            else if looks_like_site { Url::parse(&format!("https://{input}")) }
            else { Url::parse_with_params("https://html.duckduckgo.com/html/", &[("q", input)]) };
        match url {
            Ok(u) => self.tab().load(u),
            Err(e) => self.status(&format!("bad address: {e}")),
        }
    }
    fn command(self: &Rc<Self>, line: &str) {
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        match (cmd, arg) {
            ("help", "") => self.show("help", HELP),
            ("home", "") => self.tab().load(data_url(include_str!("start.html"))),
            ("exit", "") => { self.quit.set(true); self.window.request_redraw(); }
            ("back", "") => { self.tab().go_back(1); }
            ("forward", "") => { self.tab().go_forward(1); }
            ("reload", "") => self.tab().reload(),
            ("newtab", "") => {
                let v = self.view(self.page.clone(), data_url(include_str!("start.html")));
                self.tabs.borrow_mut().push(v);
                let n = self.tabs.borrow().len() - 1;
                self.switch(n);
            }
            ("tab", n) => match n.parse::<usize>() {
                Ok(n) if n >= 1 && n <= self.tabs.borrow().len() => self.switch(n - 1),
                _ => self.status("no such tab"),
            },
            ("close", n) => {
                let len = self.tabs.borrow().len();
                if len == 1 { return self.status("last tab, type exit to quit"); }
                let now = self.active.get();
                let i = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).unwrap_or(now);
                if i >= len { return; }
                let old = self.tabs.borrow_mut().remove(i);
                drop(old);
                let next = if i < now { now - 1 } else { now.min(len - 2) };
                self.active.set(next);
                self.tab().show();
                self.status("tab closed");
                self.window.request_redraw();
            }
            ("bm", "") => match self.tab().url() {
                Some(u) => match append("bookmarks.txt", u.as_str()) {
                    Ok(()) => self.status("bookmark saved"),
                    Err(e) => self.status(&format!("could not save: {e}")),
                },
                None => self.status("nothing to save"),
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
    }
    fn draw(&self) {
        for (ctx, view) in [(&self.page, self.tab()), (&self.bar, self.prompt())] {
            let _ = ctx.make_current();
            view.paint();
            ctx.present();
        }
        let _ = self.parent.make_current();
        self.parent.prepare_for_rendering();
        let (page, bar) = sizes(self.window.inner_size(), self.window.scale_factor());
        let gl = self.parent.glow_gl_api();
        // OpenGL counts y from the bottom, so the page sits at y = 0.
        for (ctx, y, s) in [(&self.page, 0, page), (&self.bar, page.height, bar)] {
            if let Some(blit) = ctx.render_to_parent_callback() {
                blit(&gl, Rect::new(Point2D::new(0, y as i32), Size2D::new(s.width as i32, s.height as i32)));
            }
        }
        self.parent.present();
    }
}

impl WebViewDelegate for State {
    fn notify_new_frame_ready(&self, _: WebView) { self.window.request_redraw(); }
    fn notify_url_changed(&self, view: WebView, url: Url) {
        let is_tab = self.prompt.borrow().as_ref().is_some_and(|p| p.id() != view.id());
        if is_tab && url.scheme() != "data" {
            let _ = append("history.txt", url.as_str());
        }
        if is_tab { self.status("ready"); }
    }
    fn notify_page_title_changed(&self, _: WebView, _: Option<String>) { self.status("ready"); }
    fn notify_load_status_changed(&self, view: WebView, status: LoadStatus) {
        let done = matches!(status, LoadStatus::Complete);
        self.status(if done { "done" } else { "loading ......" });
        if done && view.url().is_some_and(|u| u.host_str() == Some("html.duckduckgo.com")) {
            view.evaluate_javascript(r##"
                (() => {
                    const found = [...document.querySelectorAll('.result')].filter(r => r.querySelector('.result__a'));
                    if (!found.length) return;
                    const q = document.querySelector('input[name=q]')?.value || '';
                    const add = (tag, text, css) => {
                        const e = document.createElement(tag);
                        e.textContent = text;
                        e.style.cssText = css;
                        return e;
                    };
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
                })()
            "##, |_| {});
        }
    }
    fn request_navigation(&self, view: WebView, request: NavigationRequest) {
        let from_prompt = self.prompt.borrow().as_ref().is_some_and(|p| p.id() == view.id());
        if !from_prompt { return request.allow(); }
        if request.url.scheme() == "data" { return request.allow(); }
        // Only the prompt view can issue commands; websites cannot.
        let command = request.url.query_pairs().find(|(k, _)| k == "c").map(|(_, v)| v.into_owned());
        request.deny();
        if let Some(c) = command { COMMANDS.with(|q| q.borrow_mut().push(c)); }
        self.window.request_redraw();
    }
}
thread_local!(static COMMANDS: RefCell<Vec<String>> = Default::default());

#[derive(Clone)]
struct Waker(EventLoopProxy<()>);
impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> { Box::new(self.clone()) }
    fn wake(&self) { let _ = self.0.send_event(()); }
}

struct App { waker: Waker, state: Option<Rc<State>>, mouse: PhysicalPosition<f64>, mods: ModifiersState }

impl App {
    fn pump(&self, el: &ActiveEventLoop) {
        let Some(s) = &self.state else { return };
        s.servo.spin_event_loop();
        let queued: Vec<String> = COMMANDS.with(|q| q.take());
        for c in queued { s.command(&c); }
        if s.quit.get() { el.exit(); }
    }
    /// Which view is under the mouse, and the point inside it.
    fn target(&self, s: &State) -> (WebView, WebViewPoint, bool) {
        let top = sizes(s.window.inner_size(), s.window.scale_factor()).1.height as f64;
        let in_bar = self.mouse.y < top;
        let y = if in_bar { self.mouse.y } else { self.mouse.y - top };
        let view = if in_bar { s.prompt() } else { s.tab() };
        (view, DevicePoint::new(self.mouse.x as f32, y as f32).into(), in_bar)
    }
}

impl ApplicationHandler<()> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_some() { return; }
        let window = el.create_window(Window::default_attributes().with_title("termweb")).expect("window");
        let size = window.inner_size();
        let parent = Rc::new(WindowRenderingContext::new(el.display_handle().unwrap(), window.window_handle().unwrap(), size).expect("OpenGL"));
        let _ = parent.make_current();
        let (p, b) = sizes(size, window.scale_factor());
        let page = Rc::new(parent.offscreen_context(p));
        let bar = Rc::new(parent.offscreen_context(b));
        // Web features that Servo leaves off by default.
        let mut prefs = Preferences::default();
        prefs.dom_adoptedstylesheet_enabled = true;
        prefs.dom_async_clipboard_enabled = true;
        prefs.dom_exec_command_enabled = true;
        prefs.dom_fontface_enabled = true;
        prefs.dom_indexeddb_enabled = true;
        prefs.dom_intersection_observer_enabled = true;
        prefs.dom_offscreen_canvas_enabled = true;
        prefs.dom_webgl2_enabled = true;
        prefs.layout_css_aspect_ratio_enabled = true;
        prefs.layout_css_backdrop_filter_enabled = true;
        prefs.layout_css_columns_enabled = true;
        prefs.layout_css_container_queries_enabled = true;
        prefs.layout_css_font_variations_enabled = true;
        prefs.layout_css_writing_mode_enabled = true;
        let servo = ServoBuilder::default().preferences(prefs).event_loop_waker(Box::new(self.waker.clone())).build();
        let s = Rc::new(State { window, servo, parent, page, bar, prompt: Default::default(), tabs: Default::default(),
            active: Cell::new(0), typing: Cell::new(true), quit: Cell::new(false) });
        let prompt = s.view(s.bar.clone(), data_url(include_str!("bar.html")));
        *s.prompt.borrow_mut() = Some(prompt);
        let first = s.view(s.page.clone(), data_url(include_str!("start.html")));
        s.tabs.borrow_mut().push(first);
        s.focus(true);
        self.state = Some(s);
    }
    fn user_event(&mut self, el: &ActiveEventLoop, _: ()) { self.pump(el); }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        self.pump(el);
        let Some(s) = self.state.clone() else { return };
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => s.draw(),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                s.parent.resize(size);
                let (p, b) = sizes(size, s.window.scale_factor());
                for t in s.tabs.borrow().iter() { t.resize(p); }
                s.prompt().resize(b);
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = position;
                let (view, point, _) = self.target(&s);
                view.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point)));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (view, point, in_bar) = self.target(&s);
                let button = match button {
                    winit::event::MouseButton::Left => MouseButton::Primary,
                    winit::event::MouseButton::Right => MouseButton::Secondary,
                    winit::event::MouseButton::Middle => MouseButton::Auxiliary,
                    _ => return,
                };
                let action = if state == ElementState::Pressed { s.focus(in_bar); MouseButtonAction::Down } else { MouseButtonAction::Up };
                view.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(action, button, point)));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (view, point, _) = self.target(&s);
                let (x, y, mode) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => ((x * 76.0) as f64, (y * 76.0) as f64, WheelMode::DeltaLine),
                    MouseScrollDelta::PixelDelta(d) => (d.x, d.y, WheelMode::DeltaPixel),
                };
                                view.notify_input_event(InputEvent::Wheel(WheelEvent::new(WheelDelta { x, y, z: 0.0, mode }, point, Modifiers::empty())));
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let ctrl_l = self.mods.control_key() && matches!(&event.logical_key, WKey::Character(c) if c.eq_ignore_ascii_case("l"));
                if ctrl_l || event.logical_key == WKey::Named(WNamed::Escape) {
                    s.focus(true);
                    s.prompt().evaluate_javascript("i.blur();i.focus()", |_| {});
                    return;
                }
                if self.mods.control_key() && event.state == ElementState::Pressed {
                    if let WKey::Character(c) = &event.logical_key {
                        let cmd = match c.to_lowercase().as_str() { "t" => Some("newtab"), "w" => Some("close"), _ => None };
                        if let Some(cmd) = cmd { s.command(cmd); return; }
                    }
                }
                let key = match &event.logical_key {
                    WKey::Character(c) => Key::Character(c.to_string()),
                    WKey::Named(WNamed::Space) => Key::Character(" ".into()),
                    WKey::Named(n) => Key::Named(match n {
                        WNamed::Enter => NamedKey::Enter, WNamed::Backspace => NamedKey::Backspace,
                        WNamed::Delete => NamedKey::Delete, WNamed::Tab => NamedKey::Tab,
                        WNamed::ArrowUp => NamedKey::ArrowUp, WNamed::ArrowDown => NamedKey::ArrowDown,
                        WNamed::ArrowLeft => NamedKey::ArrowLeft, WNamed::ArrowRight => NamedKey::ArrowRight,
                        WNamed::Home => NamedKey::Home, WNamed::End => NamedKey::End,
                        WNamed::PageUp => NamedKey::PageUp, WNamed::PageDown => NamedKey::PageDown,
                        WNamed::Shift => NamedKey::Shift, WNamed::Control => NamedKey::Control,
                        _ => return,
                    }),
                    _ => return,
                };
                let mut modifiers = Modifiers::empty();
                if self.mods.control_key() { modifiers |= Modifiers::CONTROL; }
                if self.mods.shift_key() { modifiers |= Modifiers::SHIFT; }
                if self.mods.alt_key() { modifiers |= Modifiers::ALT; }
                let state = if event.state == ElementState::Pressed { KeyState::Down } else { KeyState::Up };
                let k = keyboard_types::KeyboardEvent { state, key, modifiers, repeat: event.repeat, ..Default::default() };
                let view = if s.typing.get() { s.prompt() } else { s.tab() };
                view.notify_input_event(InputEvent::Keyboard(servo::KeyboardEvent::new(k)));
            }
            _ => {}
        }
        self.pump(el);
    }
}

fn main() {
    rustls::crypto::aws_lc_rs::default_provider().install_default().expect("crypto");
    let event_loop = EventLoop::with_user_event().build().expect("event loop");
    let waker = Waker(event_loop.create_proxy());
    event_loop.run_app(&mut App { waker, state: None, mouse: Default::default(), mods: Default::default() }).expect("run");
}
