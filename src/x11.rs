//! Прямые запросы к X11: активное окно, его класс, курсор, нажатие Ctrl+V через XTest.

use anyhow::{Context, Result};
use std::sync::Arc;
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

    /// Отдельная очередь до первого копирования после паузы. GTK при запуске
    /// сообщает changed также для прежнего содержимого CLIPBOARD.
    pub fn next_copy() -> Result<Self> {
        use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
        let x = Self::connect()?;
        x.conn.xfixes_query_version(2, 0)?.reply()?;
        x.conn.xfixes_select_selection_input(
            x.root, x.atom("CLIPBOARD")?, SelectionEventMask::SET_SELECTION_OWNER,
        )?.check()?;
        Ok(x)
    }

    pub fn copied(&self) -> Result<bool> {
        self.conn.sync()?;
        while let Some(event) = self.conn.poll_for_event()? {
            if let x11rb::protocol::Event::XfixesSelectionNotify(e) = event
                && e.owner != 0
            {
                return Ok(true);
            }
        }
        Ok(false)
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

    // Только в конкретном окне и только пока в буфере файлы.
    pub fn file_shortcut(&self, window: u32, enable: bool) -> Result<()> {
        use x11rb::protocol::xproto::{GrabMode, ModMask};
        let v = self.keycode(0x76, 55);
        for lock in [ModMask::default(), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2] {
            let mods = ModMask::CONTROL | lock;
            if enable {
                self.conn.grab_key(false, window, mods, v, GrabMode::ASYNC, GrabMode::ASYNC)?.check()?;
            } else {
                self.conn.ungrab_key(v, window, mods)?.check()?;
            }
        }
        Ok(())
    }

    pub fn paste_ready(&self) -> Result<bool> {
        let v = self.keycode(0x76, 55) as usize;
        let keys = self.conn.query_keymap()?.reply()?.keys;
        Ok(keys[v / 8] & (1 << (v % 8)) == 0 && !self.modifiers_held()?)
    }

    fn modifiers_held(&self) -> Result<bool> {
        let m = u16::from(self.conn.query_pointer(self.root)?.reply()?.mask);
        let held = KeyButMask::SHIFT | KeyButMask::CONTROL | KeyButMask::MOD1 | KeyButMask::MOD4;
        Ok(m & u16::from(held) != 0)
    }

    pub fn clipboard_owner(&self) -> Result<u32> {
        Ok(self.conn.get_selection_owner(self.atom("CLIPBOARD")?)?.reply()?.owner)
    }

    // XTest направляет ввод в фокус X, который может отличаться от окна EWMH.
    fn focused(&self, target: u32) -> Result<bool> {
        let mut w = self.conn.get_input_focus()?.reply()?.focus;
        while w > 1 && w != self.root {
            if w == target {
                return Ok(true);
            }
            w = self.conn.query_tree(w)?.reply()?.parent;
        }
        Ok(false)
    }

    /// true — отправлено, false — условия изменились, Err — ошибка X11.
    pub fn send_paste(&self, target: u32, shift: bool, owner: u32) -> Result<bool> {
        let ctrl = self.keycode(0xffe3, 37); // Control_L
        let shft = self.keycode(0xffe1, 50); // Shift_L
        let v = self.keycode(0x0076, 55); // v
        let mut keys = vec![ctrl];
        if shift {
            keys.push(shft);
        }
        if owner == 0 || !self.paste_ready()? || self.active_window() != Some(target)
            || !self.focused(target)? || self.clipboard_owner()? != owner
        {
            return Ok(false);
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
        Ok(true)
    }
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
    FilePaste(u32),
}

/// Смена адресата вставки и клики вне окна без захвата мыши.
pub fn watch_desktop(x: Arc<X>, tx: async_channel::Sender<DesktopEvent>) {
    use x11rb::protocol::Event;
    use x11rb::protocol::xinput::{self, ConnectionExt as _};
    std::thread::spawn(move || {
        let mask = xinput::EventMask {
            deviceid: 1, // все основные устройства
            mask: vec![xinput::XIEventMask::RAW_BUTTON_PRESS],
        };
        if x.conn.xinput_xi_query_version(2, 0).ok().and_then(|c| c.reply().ok()).is_none()
            || x.conn.xinput_xi_select_events(x.root, &[mask]).is_err()
        {
            eprintln!("copyboard: нет XInput2 — «прятать при клике мимо» не работает");
        }
        let active = x.atom("_NET_ACTIVE_WINDOW").unwrap_or(0);
        let attrs = x11rb::protocol::xproto::ChangeWindowAttributesAux::new()
            .event_mask(EventMask::PROPERTY_CHANGE);
        let _ = x.conn.change_window_attributes(x.root, &attrs);
        let pid_atom = x.atom("_NET_WM_PID").unwrap_or(0);
        while let Ok(ev) = x.conn.wait_for_event() {
            if let Event::KeyPress(key) = ev {
                if key.detail == x.keycode(0x76, 55)
                    && tx.send_blocking(DesktopEvent::FilePaste(key.event)).is_err()
                {
                    return;
                }
                continue;
            }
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
