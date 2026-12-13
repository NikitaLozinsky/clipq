//! Прямые запросы к X11: активное окно, его класс, курсор, нажатие Ctrl+V через XTest.

use anyhow::{Context, Result};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, KeyButMask,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

pub struct X {
    conn: RustConnection,
    root: u32,
}

const KEY_PRESS: u8 = 2;
const KEY_RELEASE: u8 = 3;

impl X {
    pub fn connect() -> Result<Self> {
        let (conn, screen) = x11rb::connect(None).context("нет соединения с X")?;
        let root = conn.setup().roots[screen].root;
        Ok(Self { conn, root })
    }

    fn atom(&self, name: &str) -> Result<u32> {
        Ok(self.conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
    }

    pub fn active_window(&self) -> Option<u32> {
        let atom = self.atom("_NET_ACTIVE_WINDOW").ok()?;
        let r = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::WINDOW, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        r.value32().and_then(|mut v| v.next()).filter(|&w| w != 0)
    }

    /// Класс окна (вторая строка WM_CLASS), например «firefox», «Alacritty».
    pub fn wm_class(&self, win: u32) -> String {
        let Ok(cookie) =
            self.conn.get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
        else {
            return String::new();
        };
        let Ok(r) = cookie.reply() else { return String::new() };
        let parts: Vec<&[u8]> = r.value.split(|&b| b == 0).filter(|p| !p.is_empty()).collect();
        parts
            .get(1)
            .or(parts.first())
            .map(|p| String::from_utf8_lossy(p).into_owned())
            .unwrap_or_default()
    }

    pub fn active_class(&self) -> String {
        self.active_window().map(|w| self.wm_class(w)).unwrap_or_default()
    }

    /// Положение курсора на экране.
    pub fn pointer(&self) -> Option<(i32, i32)> {
        let r = self.conn.query_pointer(self.root).ok()?.reply().ok()?;
        Some((r.root_x as i32, r.root_y as i32))
    }

    /// Левый верхний угол окна на экране.
    pub fn window_pos(&self, win: u32) -> Option<(i32, i32)> {
        let r = self.conn.translate_coordinates(win, self.root, 0, 0).ok()?.reply().ok()?;
        Some((r.dst_x as i32, r.dst_y as i32))
    }

    /// Передвинуть окно (bspwm выполняет такой запрос для плавающих окон).
    pub fn move_window(&self, win: u32, x: i32, y: i32) {
        let aux = ConfigureWindowAux::new().x(x).y(y);
        if self.conn.configure_window(win, &aux).is_ok() {
            let _ = self.conn.flush();
        }
    }

    /// Попросить оконный менеджер отдать фокус окну (EWMH _NET_ACTIVE_WINDOW).
    pub fn activate(&self, win: u32) -> Result<()> {
        let atom = self.atom("_NET_ACTIVE_WINDOW")?;
        let ev = ClientMessageEvent::new(32, win, atom, [2u32, 0, 0, 0, 0]);
        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            ev,
        )?;
        self.conn.flush()?;
        Ok(())
    }

    fn keycode(&self, keysym: u32, fallback: u8) -> u8 {
        let setup = self.conn.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let Ok(Ok(map)) = self
            .conn
            .get_keyboard_mapping(min, max - min + 1)
            .map(|c| c.reply())
        else {
            return fallback;
        };
        let per = map.keysyms_per_keycode as usize;
        if per == 0 {
            return fallback;
        }
        // сначала первая колонка (латинская раскладка), потом любые
        for col in 0..per {
            for (i, chunk) in map.keysyms.chunks(per).enumerate() {
                if chunk.get(col) == Some(&keysym) {
                    return min + i as u8;
                }
            }
        }
        fallback
    }

    fn modifiers_held(&self) -> bool {
        let Ok(Ok(r)) = self.conn.query_pointer(self.root).map(|c| c.reply()) else {
            return false;
        };
        let m = u16::from(r.mask);
        let held = KeyButMask::SHIFT | KeyButMask::CONTROL | KeyButMask::MOD1 | KeyButMask::MOD4;
        m & u16::from(held) != 0
    }

    /// Нажать Ctrl+V (или Ctrl+Shift+V для терминалов) в окне с фокусом.
    fn send_paste(&self, target: u32, shift: bool) -> Result<()> {
        // shift: Ctrl+Shift+V (вставка текста в терминалах), иначе Ctrl+V
        // ждём, пока пользователь отпустит Super/Shift/Ctrl (до 1 с)
        let start = Instant::now();
        while self.modifiers_held() && start.elapsed() < Duration::from_millis(1000) {
            std::thread::sleep(Duration::from_millis(15));
        }
        if self.modifiers_held() || self.active_window() != Some(target) {
            return Ok(());
        }
        let ctrl = self.keycode(0xffe3, 37); // Control_L
        let shft = self.keycode(0xffe1, 50); // Shift_L
        let v = self.keycode(0x0076, 55); // v
        let mut keys = vec![ctrl];
        if shift {
            keys.push(shft);
        }
        for &k in &keys {
            self.conn.xtest_fake_input(KEY_PRESS, k, 0, self.root, 0, 0, 0)?;
        }
        self.conn.xtest_fake_input(KEY_PRESS, v, 0, self.root, 0, 0, 0)?;
        self.conn.xtest_fake_input(KEY_RELEASE, v, 0, self.root, 0, 0, 0)?;
        for &k in keys.iter().rev() {
            self.conn.xtest_fake_input(KEY_RELEASE, k, 0, self.root, 0, 0, 0)?;
        }
        self.conn.flush()?;
        self.conn.sync()?;
        Ok(())
    }
}

/// Вернуть фокус окну `target` и вставить. Выполняется в отдельном потоке.
pub fn paste_into(target: Option<u32>, shift: bool) {
    let Some(w) = target else { return };
    std::thread::spawn(move || {
        let Ok(x) = X::connect() else { return };
        // окно copyboard успевает скрыться, фокус возвращается
        std::thread::sleep(Duration::from_millis(60));
        if x.active_window() != Some(w) {
            let _ = x.activate(w);
        }
        let start = Instant::now();
        while x.active_window() != Some(w) && start.elapsed() < Duration::from_millis(400) {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(40));
        let _ = x.send_paste(w, shift);
    });
}

/// Окно под курсором в момент клика: его WM_CLASS и PID (пустые, если не заданы).
#[derive(Debug, Clone)]
pub struct Click {
    pub class: String,
    pub pid: Option<u32>,
}

pub enum DesktopEvent {
    Click(Click),
    Focus(u32, String),
}

/// Смена адресата вставки и клики вне окна без захвата мыши.
pub fn watch_desktop(tx: async_channel::Sender<DesktopEvent>) {
    use x11rb::protocol::Event;
    use x11rb::protocol::xinput::{self, ConnectionExt as _};
    std::thread::spawn(move || {
        let Ok(x) = X::connect() else { return };
        if x.conn.xinput_xi_query_version(2, 0).ok().and_then(|c| c.reply().ok()).is_none() {
            eprintln!("copyboard: нет XInput2 — «прятать при клике мимо» не работает");
            return;
        }
        let mask = xinput::EventMask {
            deviceid: 1, // все основные устройства
            mask: vec![xinput::XIEventMask::RAW_BUTTON_PRESS],
        };
        if x.conn.xinput_xi_select_events(x.root, &[mask]).is_err() || x.conn.flush().is_err() {
            return;
        }
        let active = x.atom("_NET_ACTIVE_WINDOW").unwrap_or(0);
        let attrs = x11rb::protocol::xproto::ChangeWindowAttributesAux::new()
            .event_mask(EventMask::PROPERTY_CHANGE);
        let _ = x.conn.change_window_attributes(x.root, &attrs);
        let pid_atom = x.atom("_NET_WM_PID").unwrap_or(0);
        while let Ok(ev) = x.conn.wait_for_event() {
            if let Event::PropertyNotify(p) = &ev
                && p.atom == active
                && let Some(w) = x.active_window()
                && tx.send_blocking(DesktopEvent::Focus(w, x.wm_class(w))).is_err()
            {
                return;
            }
            let Event::XinputRawButtonPress(e) = ev else { continue };
            // 1–3 — кнопки; 4–7 — колесо, его не считаем
            if !(1..=3).contains(&e.detail) {
                continue;
            }
            let Ok(Ok(p)) = x.conn.query_pointer(x.root).map(|c| c.reply()) else { continue };
            let win = p.child;
            let (class, pid) = if win == 0 {
                (String::new(), None)
            } else {
                let pid = x
                    .conn
                    .get_property(false, win, pid_atom, AtomEnum::CARDINAL, 0, 1)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .and_then(|r| r.value32().and_then(|mut v| v.next()));
                (x.wm_class(win), pid)
            };
            if tx.send_blocking(DesktopEvent::Click(Click { class, pid })).is_err() {
                return;
            }
        }
    });
}
