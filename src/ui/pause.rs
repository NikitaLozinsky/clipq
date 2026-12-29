//! Пауза автоматического захвата. Явные действия со старой историей остаются доступны.
use super::{ConfigError, Notice, Store, Ui, X, label, store};
use gtk4::{glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const HINT: &str = "Пауза сохраняется после перезапуска. Другие менеджеры буфера продолжат запись.";
const MANUAL: i64 = i64::MAX;

pub(super) struct Pause {
    pub menu: gtk4::MenuButton,
    pub notice: Notice,
    until: Cell<i64>,
    timer: RefCell<Option<glib::SourceId>>,
    marker: PathBuf,
    next: RefCell<Option<X>>,
}

fn status(until: i64, now: i64) -> Option<String> {
    if until == MANUAL {
        return Some("История на паузе".into());
    }
    if until <= now {
        return None;
    }
    let secs = (until - now + 999) / 1000;
    Some(format!("История на паузе · {}:{:02}", secs / 60, secs % 60))
}

impl Pause {
    pub fn new() -> Self {
        let menu = gtk4::MenuButton::builder()
            .child(&gtk4::Label::new(Some("Ⅱ")))
            .tooltip_text(format!("Приостановить запись. {HINT}"))
            .build();
        menu.add_css_class("tool");
        menu.update_property(&[gtk4::accessible::Property::Label("Приостановить запись")]);
        let notice = Notice::new("Продолжить");
        notice.row.set_tooltip_text(Some(HINT));
        Self {
            menu,
            notice,
            until: Cell::new(0),
            timer: RefCell::default(),
            marker: Store::path().with_file_name("capture.pause"),
            next: RefCell::default(),
        }
    }

    pub fn waiting(&self) -> bool {
        if let Some(x) = self.next.borrow().as_ref()
            && !matches!(x.copied(), Ok(true))
        {
            return true;
        }
        if self.next.take().is_some() {
            // Теперь прежнее содержимое точно сменилось.
            if let Err(e) = std::fs::remove_file(&self.marker) {
                eprintln!("copyboard: не удалось удалить отметку паузы: {e}");
            }
        }
        false
    }
}

impl Ui {
    pub(super) fn capture_blocked(&self) -> bool {
        self.pause.until.get() != 0
            || matches!(
                self.config_error.get(),
                Some(ConfigError::Invalid | ConfigError::Read)
            )
    }

    pub(super) fn init_pause(self: &Rc<Self>) {
        let pop = gtk4::Popover::new();
        pop.add_css_class("copyboard-pop");
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
        panel.append(&label("Приостановить запись", &["help-title"]));
        for (name, minutes) in [
            ("На 5 минут", 5),
            ("На 15 минут", 15),
            ("На 60 минут", 60),
            ("До возобновления", 0),
        ] {
            let button = gtk4::Button::with_label(name);
            let ui = self.clone();
            button.connect_clicked(move |_| {
                ui.pause.menu.popdown();
                ui.set_pause(if minutes == 0 {
                    MANUAL
                } else {
                    store::now() + minutes * 60_000
                });
            });
            panel.append(&button);
        }
        let hint = label(HINT, &["help-desc"]);
        hint.set_wrap(true);
        hint.set_max_width_chars(27);
        panel.append(&hint);
        pop.set_child(Some(&panel));
        let menu = self.pause.menu.clone();
        pop.connect_visible_notify(move |p| menu.set_has_tooltip(!p.is_visible()));
        self.pause.menu.set_popover(Some(&pop));
        let ui = self.clone();
        self.pause
            .notice
            .button
            .connect_clicked(move |_| ui.set_pause(0));

        let until = match std::fs::read_to_string(&self.pause.marker) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            result => result
                .ok()
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(MANUAL),
        };
        self.apply_pause(if until > store::now() { until } else { 0 });
    }

    fn set_pause(self: &Rc<Self>, until: i64) {
        let saved = glib::file_set_contents_full(
            &self.pause.marker,
            until.to_string().as_bytes(),
            glib::FileSetContentsFlags::CONSISTENT,
            0o600,
        );
        if saved.is_err() {
            if until != 0 {
                self.apply_pause(MANUAL);
                self.history_error(
                    "Пауза действует только до перезапуска. Проверьте доступ к истории.",
                );
            } else {
                self.history_error("Не удалось сохранить возобновление. История на паузе.");
                self.apply_pause(MANUAL);
            }
            return;
        }
        self.apply_pause(until);
    }

    fn apply_pause(self: &Rc<Self>, until: i64) {
        let p = &self.pause;
        if let Some(timer) = p.timer.take() {
            timer.remove();
        }
        p.next.take();
        let until = if until == 0 {
            match X::next_copy() {
                Ok(x) => {
                    *p.next.borrow_mut() = Some(x);
                    0
                }
                Err(_) => {
                    self.history_error("Нет доступа к XFixes. История остаётся на паузе.");
                    MANUAL
                }
            }
        } else {
            until
        };
        p.until.set(until);
        self.capture_gen.set(self.capture_gen.get() + 1);
        self.file_repeats.set(0);
        if let Some(provider) = self.file_text.take()
            && let Some(display) = gtk4::gdk::Display::default()
            && display.clipboard().content().as_ref() == Some(&provider)
        {
            let files = super::clip::provider_files(&self.copied_files.borrow());
            if !self.set_clipboard(&files) {
                self.history_error("Не удалось вернуть список файлов в буфер");
            }
        }
        self.copied_files.borrow_mut().clear();
        self.update_file_shortcut();
        p.notice.row.set_visible(until != 0);
        let Some(text) = status(until, store::now()) else {
            return;
        };
        p.notice.text.set_text(&text);
        if until == MANUAL {
            return;
        }
        let ui = self.clone();
        let timer = glib::timeout_add_local(Duration::from_secs(1), move || {
            if let Some(text) = status(until, store::now()) {
                ui.pause.notice.text.set_text(&text);
                glib::ControlFlow::Continue
            } else {
                ui.pause.timer.take();
                ui.set_pause(0);
                glib::ControlFlow::Break
            }
        });
        *p.timer.borrow_mut() = Some(timer);
    }
}

#[test]
fn countdown() {
    for minutes in [5, 15, 60] {
        let end = minutes * 60_000;
        assert!(status(end, 0).unwrap().ends_with(&format!("{minutes}:00")));
        assert!(
            status(end, 1_000)
                .unwrap()
                .ends_with(&format!("{}:59", minutes - 1))
        );
        assert!(status(end, end - 1).unwrap().ends_with("0:01"));
        assert!(status(end, end).is_none());
    }
    assert!(status(MANUAL, 123).is_some());
}
