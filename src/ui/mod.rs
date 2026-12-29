//! Окно истории: поиск, фильтры, карточки записей, выбор нескольких, правка, вставка.

mod export;
mod pause;
mod settings;
mod style;

use crate::commands::{self, Payload, Undo};
use crate::ocr::Job;
use std::sync::Arc;
use crate::clip::{self, Captured};
use crate::config::{ColumnLayout, Config, ConfigError, IconPos, KindStyle, Position};
use crate::file_content::{self, Content, Mode};
use crate::fmt::{self, EditOp, PasteFmt, PasteKeys};
use crate::store::{self, Item, Kind, NewItem, Store};
use crate::x11::{self, X};
use anyhow::Result;
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib, pango};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Text,
    Images,
    Files,
    Pinned,
}

const FILTERS: [(Filter, &str, &str); 5] = [
    (Filter::All, "Все", "Все записи"),
    (Filter::Text, "Текст", "Только текст"),
    (Filter::Images, "Картинки", "Только картинки"),
    (Filter::Files, "Файлы", "Только файлы"),
    (Filter::Pinned, "★", "Закреплённые"),
];

const PAGE: usize = 32;
const SMALL: usize = 96;

pub struct Ui {
    app: gtk4::Application,
    win: gtk4::ApplicationWindow,
    cfg: RefCell<Config>,
    store: Store,
    x: Option<std::sync::Arc<X>>,
    file_shortcut: Cell<Option<u32>>,
    copied_files: RefCell<Vec<String>>,
    file_owner: Cell<u32>,
    file_text: RefCell<Option<gdk::ContentProvider>>,
    file_repeats: Cell<u8>,
    paste_seq: Cell<u64>,
    ocr: RefCell<Option<(Arc<Job>, bool)>>,
    items: RefCell<Vec<store::Entry>>,
    // Порядок строк GTK. Для длинной истории загружено только начало.
    row_ids: RefCell<Vec<i64>>,
    // В короткой истории при поиске прячем строки без пересоздания.
    hidden: RefCell<std::collections::HashSet<i64>>,
    textures: RefCell<HashMap<i64, gdk::Texture>>,
    dirty: Cell<bool>,

    stack: gtk4::Stack,
    list: gtk4::ListBox,
    scroll: gtk4::ScrolledWindow,
    search: gtk4::SearchEntry,
    query: RefCell<store::Search>,
    filter: Cell<Filter>,
    filter_btns: Vec<gtk4::ToggleButton>,
    count_label: gtk4::Label,
    help_btn: gtk4::MenuButton,
    keep_open: gtk4::ToggleButton,

    /// Выделенные записи (Ctrl/Shift+клик, Shift+стрелки).
    checked: RefCell<BTreeSet<i64>>,
    /// Откуда считать промежуток для Shift.
    anchor: Cell<Option<i64>>,
    /// Значки типа в карточках (по индексу строки) и их обычная иконка.
    chips: RefCell<Vec<(gtk4::Image, &'static str)>>,
    sel_bar: gtk4::Revealer,
    sel_label: gtk4::Label,

    css: gtk4::CssProvider,
    wall: gtk4::Picture,

    toast: gtk4::Revealer,
    toast_label: gtk4::Label,
    toast_undo: gtk4::Button,
    toast_timer: RefCell<Option<glib::SourceId>>,
    undo: RefCell<Option<Undo>>,

    editing: Cell<Option<i64>>,
    editor: gtk4::TextView,
    edit_title: gtk4::Label,
    edit_error: gtk4::Label,

    fr_find: gtk4::Entry,
    fr_with: gtk4::Entry,
    fr_regex: gtk4::CheckButton,
    fr_case: gtk4::CheckButton,
    fr_status: gtk4::Label,

    prev_window: Cell<Option<u32>>,
    prev_class: RefCell<String>,
    was_active: Cell<bool>,
    dialog_open: Cell<bool>,
    capture_gen: Cell<u64>,
    session: Cell<u64>,
    skipped: RefCell<Option<String>>,
    /// Запись, которую copyboard сейчас держит в буфере (правка обновляет и буфер).
    in_clipboard: Cell<Option<i64>>,
    save_pending: Cell<bool>,
    config_error: Cell<Option<ConfigError>>,
    config_notice: Notice,
    pause: pause::Pause,
}

struct Notice {
    row: gtk4::Box,
    text: gtk4::Label,
    button: gtk4::Button,
}

impl Notice {
    fn new(action: &str) -> Self {
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let text = label("", &["sel-count"]);
        text.set_hexpand(true);
        text.set_wrap(true);
        let button = gtk4::Button::with_label(action);
        button.add_css_class("suggested");
        row.append(&text);
        row.append(&button);
        row.set_visible(false);
        Self { row, text, button }
    }
}

fn icon_button(icon: &str, tip: &str) -> gtk4::Button {
    let b = gtk4::Button::from_icon_name(icon);
    b.set_tooltip_text(Some(tip));
    b
}

fn label(text: &str, classes: &[&str]) -> gtk4::Label {
    let l = gtk4::Label::new(Some(text));
    l.set_xalign(0.0);
    for c in classes {
        l.add_css_class(c);
    }
    l
}

/// «только что», «5 мин назад», «вчера, 14:02».
fn ago(ms: i64) -> String {
    let secs = (store::now() - ms) / 1000;
    if secs < 45 {
        return "только что".into();
    }
    if secs < 3600 {
        return format!("{} мин назад", (secs + 30) / 60);
    }
    let Ok(t) = glib::DateTime::from_unix_local(ms / 1000) else { return String::new() };
    let Ok(now) = glib::DateTime::now_local() else { return String::new() };
    let fmt_s = |f: &str| t.format(f).map(|s| s.to_string()).unwrap_or_default();
    if t.ymd() == now.ymd() {
        fmt_s("сегодня, %H:%M")
    } else if now.add_days(-1).map(|y| y.ymd() == t.ymd()).unwrap_or(false) {
        fmt_s("вчера, %H:%M")
    } else if t.year() == now.year() {
        fmt_s("%d.%m, %H:%M")
    } else {
        fmt_s("%d.%m.%Y")
    }
}

/// Клавиши и приёмы для всплывающей шпаргалки «?».
const SHORTCUTS: &[(&str, &str)] = &[
    ("Enter, клик", "вставить"),
    ("Shift+Enter", "путь к картинке / текст без оформления"),
    ("Alt+Enter", "ссылка на картинку в Markdown"),
    ("Ctrl+Enter, ПКМ", "вставить как… (форматы)"),
    ("Alt+1…9", "вставить N-ю запись"),
    ("Ctrl+клик", "выделить записи по одной"),
    ("Shift+клик", "выделить промежуток"),
    ("Shift+↑ ↓", "расширить выделение"),
    ("Ctrl+A, Ctrl+Space", "выделить все / текущую"),
    ("Enter при выделении", "вставить выделенное вместе"),
    ("Ctrl+C", "скопировать, не вставляя"),
    ("Del", "удалить незакреплённые"),
    ("Ctrl+Z", "отменить удаление или правку"),
    ("Ctrl+E", "изменить запись"),
    ("Ctrl+P", "закрепить / открепить"),
    ("Ctrl+H", "найти и заменить"),
    ("← →, Ctrl+Tab", "вкладки: все / текст / картинки / файлы / ★"),
    ("Alt+V", "вставить текст с картинки (распознать)"),
    ("Ctrl+Alt+V", "текст с картинки — в буфер и открыть правку"),
    ("Ctrl+,", "настройки"),
    ("Esc", "снять выделение → очистить поиск → закрыть"),
];

fn help_popover() -> gtk4::Popover {
    let grid = gtk4::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(16);
    grid.add_css_class("help");
    let title = label("Клавиши и приёмы", &["help-title"]);
    grid.attach(&title, 0, 0, 2, 1);
    for (i, (k, d)) in SHORTCUTS.iter().enumerate() {
        grid.attach(&label(k, &["kbd"]), 0, i as i32 + 1, 1, 1);
        grid.attach(&label(d, &["help-desc"]), 1, i as i32 + 1, 1, 1);
    }
    let pop = gtk4::Popover::new();
    pop.add_css_class("copyboard-pop");
    pop.set_has_arrow(false);
    pop.set_child(Some(&grid));
    pop
}

fn parse_target(p: Option<&glib::Variant>) -> String {
    p.and_then(|v| v.get::<String>()).unwrap_or_default()
}

impl Ui {
    pub fn new(app: &gtk4::Application) -> Result<Rc<Ui>> {
        let loaded = Config::load();
        let config_error = loaded.as_ref().err().copied();
        let cfg = loaded.unwrap_or_default();
        let store = Store::open()?;
        store.purge_deleted()?;

        let win = gtk4::ApplicationWindow::builder()
            .application(app)
            .title("Copyboard")
            .decorated(false)
            .default_width(cfg.width)
            .default_height(cfg.height)
            .hide_on_close(true)
            .build();
        win.add_css_class("copyboard");

        // --- шапка: название и кнопки ---
        let brand = gtk4::Box::new(gtk4::Orientation::Horizontal, 9);
        brand.set_hexpand(true);
        let dot = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        dot.add_css_class("brand-dot");
        dot.set_valign(gtk4::Align::Center);
        brand.append(&dot);
        let title = label("Copyboard", &["brand"]);
        title.set_ellipsize(pango::EllipsizeMode::End);
        brand.append(&title);
        let help_btn = gtk4::MenuButton::builder()
            .child(&gtk4::Label::new(Some("?")))
            .popover(&help_popover())
            .build();
        help_btn.add_css_class("tool");
        help_btn.update_property(&[gtk4::accessible::Property::Label("Горячие клавиши")]);

        let clear_btn = icon_button("user-trash-symbolic", "Очистить историю, кроме закреплённых (Ctrl+Shift+Del)");
        clear_btn.set_action_name(Some("win.clear"));
        clear_btn.add_css_class("tool");
        clear_btn.add_css_class("trash");
        clear_btn.add_css_class("danger");
        let settings_btn = icon_button("cb-settings-symbolic", "Настройки (Ctrl+,)");
        settings_btn.set_action_name(Some("win.settings"));
        settings_btn.add_css_class("tool");
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        top.add_css_class("topbar");
        top.append(&brand);
        let pause = pause::Pause::new();
        top.append(&pause.menu);
        top.append(&help_btn);
        top.append(&clear_btn);
        top.append(&settings_btn);
        let divider = gtk4::Separator::new(gtk4::Orientation::Vertical);
        divider.add_css_class("tool-divider");
        top.append(&divider);
        let keep_open = gtk4::ToggleButton::builder()
            .icon_name("cb-pin-symbolic")
            .tooltip_text("Закрепить окно поверх других")
            .build();
        keep_open.add_css_class("tool");
        keep_open.add_css_class("keep-open");
        top.append(&keep_open);
        let close = icon_button("window-close-symbolic", "Закрыть окно");
        close.add_css_class("tool");
        close.add_css_class("danger");
        top.append(&close);

        let search = gtk4::SearchEntry::builder()
            .placeholder_text("Поиск в истории")
            .hexpand(true)
            .search_delay(40)
            .build();
        search.add_css_class("search");

        let filters = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        filters.add_css_class("filters");
        let chips = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        chips.add_css_class("chips");
        let mut filter_btns: Vec<gtk4::ToggleButton> = Vec::new();
        for (_, name, tip) in FILTERS {
            let b = gtk4::ToggleButton::with_label(name);
            b.set_tooltip_text(Some(tip));
            if let Some(first) = filter_btns.first() {
                b.set_group(Some(first));
            }
            chips.append(&b);
            filter_btns.push(b);
        }
        filter_btns[0].set_active(true);
        let tabs = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .hexpand(true)
            .child(&chips)
            .build();
        filters.append(&tabs);
        let count_label = label("", &["meta"]);
        count_label.set_xalign(1.0);
        filters.append(&count_label);
        let replace = icon_button("cb-replace-symbolic", "Найти и заменить (Ctrl+H)");
        replace.set_action_name(Some("win.replace"));
        replace.add_css_class("tool");
        filters.append(&replace);

        let list = gtk4::ListBox::new();
        list.set_selection_mode(gtk4::SelectionMode::Single);
        list.set_activate_on_single_click(true);
        let placeholder = label("Здесь будет всё, что вы копируете", &["placeholder"]);
        placeholder.set_xalign(0.5);
        placeholder.set_wrap(true);
        list.set_placeholder(Some(&placeholder));
        let scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();

        // --- панель выделенных (появляется сама, когда что-то выделено) ---
        let sel_label = label("", &["sel-count"]);
        sel_label.set_hexpand(true);
        let sel_all = icon_button("edit-select-all-symbolic", "Выделить все видимые (Ctrl+A)");
        let sel_pin = icon_button("cb-pin-symbolic", "Закрепить / открепить выделенные (Ctrl+P)");
        let sel_del = icon_button("user-trash-symbolic", "Удалить выделенные, кроме закреплённых (Del)");
        sel_del.add_css_class("danger");
        let sel_none = icon_button("window-close-symbolic", "Снять выделение (Esc)");
        let sel_paste = gtk4::Button::with_label("Вставить вместе");
        sel_paste.add_css_class("suggested");
        sel_paste.set_hexpand(true);
        sel_paste.set_tooltip_text(Some("По порядку копирования. Картинки — файлами, вместе с текстом — путями (Enter)"));
        let sel_merge = gtk4::Button::with_label("Объединить");
        sel_merge.set_tooltip_text(Some("Сделать из выделенного одну новую запись"));
        let edit_menu = gio::Menu::new();
        let ops = gio::Menu::new();
        for op in EditOp::ALL {
            let mi = gio::MenuItem::new(Some(op.label()), None);
            mi.set_action_and_target_value(Some("win.edit-op"), Some(&op.id().to_variant()));
            ops.append_item(&mi);
        }
        edit_menu.append_section(None, &ops);
        let fr = gio::Menu::new();
        fr.append(Some("Найти и заменить…"), Some("win.replace"));
        edit_menu.append_section(None, &fr);
        let sel_edit = gtk4::MenuButton::builder()
            .label("Правка")
            .tooltip_text("Изменить выделенные записи")
            .menu_model(&edit_menu)
            .build();
        let sel_top = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        for w in [
            sel_label.upcast_ref::<gtk4::Widget>(),
            sel_all.upcast_ref(),
            sel_pin.upcast_ref(),
            sel_del.upcast_ref(),
            sel_none.upcast_ref(),
        ] {
            sel_top.append(w);
        }
        let sel_bottom = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        if cfg.width < 440 { sel_bottom.set_orientation(gtk4::Orientation::Vertical); }
        for w in [sel_paste.upcast_ref::<gtk4::Widget>(), sel_merge.upcast_ref(), sel_edit.upcast_ref()] {
            sel_bottom.append(w);
        }
        let sel_box = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        sel_box.add_css_class("selbar");
        sel_box.append(&sel_top);
        sel_box.append(&sel_bottom);
        let sel_bar = gtk4::Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideUp)
            .transition_duration(160)
            .child(&sel_box)
            .build();

        let list_page = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        list_page.append(&scroll);
        list_page.append(&sel_bar);

        // --- страница правки ---
        let edit_back = icon_button("go-previous-symbolic", "Назад (Esc)");
        let edit_title = label("Правка записи", &["title"]);
        edit_title.set_hexpand(true);
        let edit_new = gtk4::Button::with_label("Как новую");
        edit_new.set_tooltip_text(Some("Сохранить копией, исходная запись не меняется"));
        let edit_paste = gtk4::Button::with_label("Вставить");
        edit_paste.set_tooltip_text(Some("Сохранить и вставить"));
        let edit_save = gtk4::Button::with_label("Сохранить");
        edit_save.add_css_class("suggested");
        edit_save.set_tooltip_text(Some("Сохранить (Ctrl+S)"));
        edit_paste.set_tooltip_text(Some("Сохранить и вставить (Ctrl+Enter)"));
        edit_title.set_ellipsize(pango::EllipsizeMode::End);
        let edit_head = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        edit_head.append(&edit_back);
        edit_head.append(&edit_title);
        let edit_btns = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        edit_btns.set_halign(gtk4::Align::End);
        edit_btns.append(&edit_new);
        edit_btns.append(&edit_paste);
        edit_btns.append(&edit_save);
        let editor = gtk4::TextView::builder()
            .wrap_mode(gtk4::WrapMode::WordChar)
            .top_margin(10)
            .bottom_margin(10)
            .left_margin(10)
            .right_margin(10)
            .build();
        editor.add_css_class("editor");
        let edit_scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&editor)
            .build();
        let edit_page = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        edit_page.append(&edit_head);
        edit_page.append(&edit_scroll);
        let edit_error = gtk4::Label::builder().wrap(true).visible(false)
            .wrap_mode(pango::WrapMode::WordChar).build();
        edit_page.append(&edit_error);
        edit_page.append(&edit_btns);

        // --- найти и заменить ---
        let fr_back = icon_button("go-previous-symbolic", "Назад (Esc)");
        let fr_head = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        fr_head.append(&fr_back);
        fr_head.append(&label("Найти и заменить", &["title"]));
        let fr_find = gtk4::Entry::builder().placeholder_text("Что найти").build();
        let fr_with = gtk4::Entry::builder().placeholder_text("Чем заменить").build();
        let fr_regex = gtk4::CheckButton::with_label("Регулярное выражение");
        fr_regex.set_tooltip_text(Some("В замене $1, $2 — найденные группы"));
        let fr_case = gtk4::CheckButton::with_label("Учитывать регистр");
        let fr_apply = gtk4::Button::with_label("Заменить");
        fr_apply.add_css_class("suggested");
        fr_apply.set_halign(gtk4::Align::Start);
        let fr_status = label("", &["meta"]);
        fr_status.set_wrap(true);
        let fr_page = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        for w in [
            fr_head.upcast_ref::<gtk4::Widget>(),
            fr_find.upcast_ref(),
            fr_with.upcast_ref(),
            fr_regex.upcast_ref(),
            fr_case.upcast_ref(),
            fr_apply.upcast_ref(),
            fr_status.upcast_ref(),
        ] {
            fr_page.append(w);
        }

        let stack = gtk4::Stack::new();
        // Минимальная ширина скрытого редактора иначе вытесняет меню карточки за край.
        stack.set_hhomogeneous(false);
        stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        stack.set_transition_duration(120);
        stack.add_named(&list_page, Some("list"));
        stack.add_named(&edit_page, Some("edit"));
        stack.add_named(&fr_page, Some("replace"));
        let frame = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        frame.set_margin_top(14);
        frame.set_margin_bottom(10);
        frame.set_margin_start(14);
        frame.set_margin_end(14);
        frame.append(&top);
        let config_notice = Notice::new("Повторить");
        config_notice.button.set_tooltip_text(Some("При ошибке чтения загрузить файл заново, заменив временные настройки. При ошибке записи сохранить текущие."));
        frame.append(&pause.notice.row);
        frame.append(&config_notice.row);
        let list_tools = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        list_tools.append(&search);
        list_tools.append(&filters);
        frame.append(&list_tools);
        // Широкая страница не должна вытолкнуть кнопки шапки за край окна.
        let body = gtk4::Overlay::new();
        body.set_vexpand(true);
        body.add_overlay(&stack);
        frame.append(&body);
        stack.connect_visible_child_name_notify(move |s| {
            let list = s.visible_child_name().as_deref() == Some("list");
            list_tools.set_visible(list);
            divider.set_visible(list);
            settings_btn.set_visible(list);
            clear_btn.set_visible(list);
        });

        // --- слои: фон, обои, затемнение, содержимое, подсказка ---
        let bg = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        bg.add_css_class("bg");
        bg.set_hexpand(true);
        bg.set_vexpand(true);
        let wall = gtk4::Picture::new();
        wall.add_css_class("wall");
        wall.set_content_fit(gtk4::ContentFit::Cover);
        wall.set_can_shrink(true);
        wall.set_can_target(false);
        let dim = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        dim.add_css_class("dim");
        dim.set_can_target(false);

        let toast_label = label("", &[]);
        toast_label.set_wrap(true);
        let toast_undo = gtk4::Button::with_label("Отменить");
        toast_undo.add_css_class("suggested");
        let toast_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        toast_box.add_css_class("toast");
        toast_box.append(&toast_label);
        toast_box.append(&toast_undo);
        let toast = gtk4::Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideUp)
            .halign(gtk4::Align::Center)
            .valign(gtk4::Align::End)
            .child(&toast_box)
            .build();

        let overlay = gtk4::Overlay::new();
        overlay.add_css_class("frame");
        overlay.set_overflow(gtk4::Overflow::Hidden);
        overlay.set_child(Some(&bg));
        overlay.add_overlay(&wall);
        overlay.add_overlay(&dim);
        overlay.add_overlay(&frame);
        overlay.add_overlay(&toast);
        win.set_child(Some(&overlay));

        let css = gtk4::CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            install_icons(&display);
            gtk4::style_context_add_provider_for_display(
                &display,
                &css,
                gtk4::STYLE_PROVIDER_PRIORITY_USER,
            );
        }

        let ui = Rc::new(Ui {
            app: app.clone(),
            win,
            cfg: RefCell::new(cfg),
            store,
            x: X::connect().ok().map(std::sync::Arc::new),
            file_shortcut: Cell::new(None),
            file_owner: Cell::new(0),
            file_text: RefCell::new(None),
            file_repeats: Cell::new(0),
            paste_seq: Cell::new(0),
            ocr: RefCell::new(None),
            copied_files: RefCell::new(Vec::new()),
            items: RefCell::new(Vec::new()),
            row_ids: RefCell::new(Vec::new()),
            hidden: RefCell::default(),
            textures: RefCell::new(HashMap::new()),
            dirty: Cell::new(true),
            stack,
            list,
            scroll,
            search,
            query: RefCell::default(),
            filter: Cell::new(Filter::All),
            filter_btns,
            count_label,
            help_btn,
            keep_open,
            checked: RefCell::new(BTreeSet::new()),
            anchor: Cell::new(None),
            chips: RefCell::new(Vec::new()),
            sel_bar,
            sel_label,
            css,
            wall,
            toast,
            toast_label,
            toast_undo,
            toast_timer: RefCell::new(None),
            undo: RefCell::new(None),
            editing: Cell::new(None),
            editor,
            edit_title,
            edit_error,
            fr_find,
            fr_with,
            fr_regex,
            fr_case,
            fr_status,
            prev_window: Cell::new(None),
            prev_class: RefCell::new(String::new()),
            was_active: Cell::new(false),
            dialog_open: Cell::new(false),
            capture_gen: Cell::new(0),
            session: Cell::new(0),
            skipped: RefCell::new(None),
            in_clipboard: Cell::new(None),
            save_pending: Cell::new(false),
            config_notice,
            pause,
            config_error: Cell::new(None),
        });

        ui.report_config(config_error);
        let u = ui.clone();
        ui.config_notice.button.connect_clicked(move |_| u.retry_config());
        let weak = Rc::downgrade(&ui);
        app.connect_shutdown(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.flush_config();
                ui.stop_ocr();
            }
        });
        ui.apply_style();
        ui.connect_signals(
            [&sel_all, &sel_paste, &sel_merge, &sel_pin, &sel_del, &sel_none],
            [&edit_back, &edit_new, &edit_paste, &edit_save],
            [&fr_back, &fr_apply],
        );
        ui.install_actions();
        ui.drag_by(&top);
        let u = ui.clone();
        close.connect_clicked(move |_| {
            u.keep_open.set_active(false);
            u.hide();
        });
        let u = ui.clone();
        ui.win.connect_close_request(move |_| {
            u.hide();
            glib::Propagation::Stop
        });
        let u = ui.clone();
        ui.keep_open.connect_toggled(move |button| {
            let pinned = button.is_active();
            button.set_tooltip_text(Some(if pinned {
                "Открепить окно и вернуть автоскрытие"
            } else {
                "Закрепить окно поверх других"
            }));
            if let Some(x) = &u.x
                && let Some(w) = x.active_window().filter(|&w| x.wm_class(w) == "copyboard")
            {
                let layer = if pinned { "above" } else { "normal" };
                let _ = std::process::Command::new("bspc")
                    .args(["node", &format!("0x{w:08X}"), "-l", layer])
                    .status();
            }
        });
        ui.init_pause();
        ui.watch_clipboard();
        // клики мимо окна (XInput2) — прятать окно
        let (tx, rx) = async_channel::unbounded();
        if let Some(x) = &ui.x {
            x11::watch_desktop(x.clone(), tx);
        }
        let ui2 = ui.clone();
        glib::spawn_future_local(async move {
            while let Ok(event) = rx.recv().await {
                match event {
                    x11::DesktopEvent::Click(click) => ui2.on_click_anywhere(&click),
                    x11::DesktopEvent::FilePaste(w) => ui2.paste_files(w),
                    x11::DesktopEvent::Focus(w, class) => {
                        ui2.update_file_shortcut();
                        if ui2.keep_open.is_active() && class != "copyboard" {
                            ui2.prev_window.set(Some(w));
                            *ui2.prev_class.borrow_mut() = class;
                        }
                    }
                }
            }
        });
        Ok(ui)
    }

    // ---------------- команды ----------------

    pub fn command(self: &Rc<Self>, line: &str, reply: Option<crate::ipc::Reply>) {
        let mut parts = line.splitn(2, ' ');
        let cmd = parts.next().unwrap_or("");
        let client_exe = parts.next().unwrap_or("").trim();
        if matches!(cmd, "toggle" | "show" | "settings") && self.maybe_reexec(client_exe, cmd) {
            return;
        }
        if cmd == "ocr" && let Ok(id) = client_exe.parse() {
            let ui = self.clone();
            glib::spawn_future_local(async move {
                let result = ui.run_ocr(id, Ocr::Copy).await;
                if let Some(reply) = reply {
                    reply.finish(result);
                }
            });
            return;
        }
        if cmd == "copy" {
            let ui = self.clone();
            let args = client_exe.to_owned();
            glib::spawn_future_local(async move {
                let result = ui.cli_copy(&args).await;
                if let Some(reply) = reply { reply.finish(result); }
            });
            return;
        }
        let result = match cmd {
            "toggle" => {
                if self.keep_open.is_active() {
                    self.win.present();
                } else if self.win.is_visible() {
                    self.hide();
                } else {
                    self.show("list");
                }
                Ok(())
            }
            "show" | "settings" => {
                self.show(if cmd == "show" { "list" } else { "settings" });
                Ok(())
            }
            "hide" if self.keep_open.is_active() => Err("окно закреплено"),
            "hide" => {
                self.hide();
                Ok(())
            }
            "clear" => self.try_clear(reply.as_ref().and_then(crate::ipc::Reply::request_id)).map_err(|_| "не удалось очистить историю"),
            "quit" => {
                self.app.quit();
                Ok(())
            }
            "ping" => Ok(()),
            _ => Err("неизвестная команда или неверные аргументы"),
        };
        if let Some(reply) = reply {
            reply.finish(result);
        }
    }

    async fn cli_copy(self: &Rc<Self>, args: &str) -> Result<(), &'static str> {
        let (item, f) = commands::copy_request(&self.store, args)?;
        let id = item.id;
        self.deliver(&item, f, false, false).await.ok_or("не удалось скопировать запись")?;
        self.finish_item(id, PasteKeys::CopyOnly);
        Ok(())
    }

    /// Бинарник пересобрали (или зовут другой) — перезапуститься им, сохранив сокет свободным.
    fn maybe_reexec(&self, client_exe: &str, then: &str) -> bool {
        let Ok(own) = std::fs::read_link("/proc/self/exe") else { return false };
        let own = own.to_string_lossy().into_owned();
        let deleted = own.ends_with(" (deleted)");
        let own_clean = own.trim_end_matches(" (deleted)").to_string();
        let target = if !client_exe.is_empty() && client_exe != own_clean {
            client_exe.to_string()
        } else if deleted {
            own_clean
        } else {
            return false;
        };
        if !std::path::Path::new(&target).exists() {
            return false;
        }
        self.flush_config();
        self.stop_ocr();
        use std::os::unix::process::CommandExt;
        // При успешном exec слушатель закроется по CLOEXEC. При ошибке сокет останется рабочим.
        let err = std::process::Command::new(&target).args(["daemon", "--then", then]).exec();
        eprintln!("copyboard: не удалось перезапуститься: {err}");
        false
    }

    // ---------------- показ и скрытие ----------------

    fn show(self: &Rc<Self>, page: &str) {
        self.paste_seq.set(self.paste_seq.get() + 1);
        self.session.set(self.session.get() + 1);
        if let Some(message) = self.skipped.borrow_mut().take() {
            self.notify(&message);
        }
        if page == "settings" && self.stack.child_by_name(page).is_none() {
            self.stack.add_named(&settings::build(self), Some(page));
        }
        if self.win.is_visible() {
            self.stack.set_visible_child_name(page);
            self.win.present();
            return;
        }
        if let Some(x) = &self.x {
            let w = x.active_window();
            self.prev_window.set(w);
            *self.prev_class.borrow_mut() = w.map(|w| x.wm_class(w)).unwrap_or_default();
        }
        if self.dirty.get() {
            self.refresh();
        }
        self.checked.borrow_mut().clear();
        self.anchor.set(None);
        if !self.search.text().is_empty() {
            self.search.set_text("");
            *self.query.borrow_mut() = store::Search::default();
            self.on_filter_changed();
        }
        self.filter_btns[0].set_active(true);
        self.stack.set_visible_child_name(page);
        self.select_first();
        self.scroll.vadjustment().set_value(0.0);
        self.place_window();
        self.was_active.set(false);
        self.apply_wallpaper();
        self.win.present();
        self.search.grab_focus();
        // своя скруглённая рамка — рамку bspwm убрать
        let ui = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(120), move || {
            let Some(x) = &ui.x else { return };
            if let Some(w) = x.active_window()
                && x.wm_class(w) == "copyboard"
            {
                let _ = std::process::Command::new("bspc")
                    .args(["config", "-n", &format!("0x{w:08X}"), "border_width", "0"])
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        });
    }

    fn hide(&self) {
        if self.keep_open.is_active() {
            return;
        }
        self.cancel_window_ocr();
        self.win.set_visible(false);
        if self.items.borrow().len() > SMALL && self.chips.borrow().len() > PAGE {
            self.dirty.set(true);
        }
        self.wall.set_file(gio::File::NONE);
        self.stack.set_visible_child_name("list");
        self.was_active.set(false);
    }

    /// Клик где угодно в сеансе: мимо окна (и его меню) — спрятать.
    fn on_click_anywhere(&self, click: &x11::Click) {
        if std::env::var_os("COPYBOARD_DEBUG").is_some() {
            eprintln!("click: {click:?}");
        }
        if !self.win.is_visible() || self.dialog_open.get() || !self.cfg.borrow().hide_on_click_outside {
            return;
        }
        if click.class == "copyboard" || click.pid == Some(std::process::id()) {
            return;
        }
        self.hide();
    }

    /// Перетаскивание окна за пустое место виджета (шапки): окно плавающее, поэтому
    /// достаточно ConfigureWindow — bspwm его выполняет. Кнопки свои клики забирают сами.
    fn drag_by(self: &Rc<Self>, w: &impl IsA<gtk4::Widget>) {
        let g = gtk4::GestureDrag::new();
        g.set_button(1);
        // (окно, его x, y, курсор x, y) в начале перетаскивания
        let start: Rc<Cell<Option<(u32, i32, i32, i32, i32)>>> = Rc::new(Cell::new(None));
        let ui = self.clone();
        let st = start.clone();
        g.connect_drag_begin(move |_, _, _| {
            st.set(None);
            let Some(x) = &ui.x else { return };
            let Some(win) = x.active_window().filter(|&w| x.wm_class(w) == "copyboard") else { return };
            if let (Some((wx, wy)), Some((px, py))) = (x.window_pos(win), x.pointer()) {
                st.set(Some((win, wx, wy, px, py)));
            }
        });
        let ui = self.clone();
        let st = start.clone();
        g.connect_drag_update(move |_, _, _| {
            let (Some(x), Some((win, wx, wy, px, py))) = (&ui.x, st.get()) else { return };
            if let Some((cx, cy)) = x.pointer() {
                x.move_window(win, wx + cx - px, wy + cy - py);
            }
        });
        let ui = self.clone();
        g.connect_drag_end(move |_, _, _| {
            // смещение жеста тут ≈ 0: виджет едет вместе с курсором — сравниваем положение окна
            let (Some(x), Some((win, wx, wy, ..))) = (&ui.x, start.take()) else { return };
            if let Some(pos) = x.window_pos(win)
                && pos != (wx, wy)
            {
                ui.cfg.borrow_mut().last_pos = Some(pos);
                ui.save_cfg_later();
            }
        });
        w.add_controller(g);
    }

    /// Положение окна: одноразовое правило bspwm перед показом.
    fn place_window(&self) {
        let cfg = self.cfg.borrow();
        self.win.set_default_size(cfg.width, cfg.height);
        let Some(display) = gdk::Display::default() else { return };
        let (px, py) = self.x.as_ref().and_then(|x| x.pointer()).unwrap_or((0, 0));
        let monitors = display.monitors();
        let mut geo = None;
        for i in 0..monitors.n_items() {
            let Some(m) = monitors.item(i).and_downcast::<gdk::Monitor>() else { continue };
            let g = m.geometry();
            let s = m.scale_factor();
            let (x, y, w, h) = (g.x() * s, g.y() * s, g.width() * s, g.height() * s);
            if geo.is_none() || (px >= x && px < x + w && py >= y && py < y + h) {
                geo = Some((x, y, w, h, s));
            }
        }
        let Some((mx, my, mw, mh, s)) = geo else { return };
        let (w, h) = ((cfg.width * s).min(mw - 20), (cfg.height * s).min(mh - 20));
        let (x, y) = match cfg.position {
            Position::Center => (mx + (mw - w) / 2, my + (mh - h) / 2),
            Position::Top => (mx + (mw - w) / 2, my + mh / 12),
            Position::Last => cfg.last_pos.unwrap_or((mx + (mw - w) / 2, my + (mh - h) / 2)),
            Position::Cursor => (
                (px - w / 2).clamp(mx + 10, mx + mw - w - 10),
                (py - 30).clamp(my + 10, my + mh - h - 10),
            ),
        };
        // класс окна — copyboard (glib::set_prgname); прежнее неиспользованное правило убрать
        let _ = std::process::Command::new("bspc").args(["rule", "-r", "copyboard:*:*"]).status();
        let rect = format!("rectangle={w}x{h}+{x}+{y}");
        let _ = std::process::Command::new("bspc")
            .args(["rule", "-a", "copyboard", "-o", "state=floating", "sticky=on", "focus=on", &rect])
            .stderr(std::process::Stdio::null())
            .status();
    }

    // ---------------- сигналы ----------------

    fn connect_signals(
        self: &Rc<Self>,
        sel: [&gtk4::Button; 6],
        edit: [&gtk4::Button; 4],
        fr: [&gtk4::Button; 2],
    ) {
        let ui = self.clone();
        self.search.connect_search_changed(move |entry| {
            *ui.query.borrow_mut() = store::Search::new(&entry.text());
            ui.on_filter_changed();
        });
        let ui = self.clone();
        self.search.connect_activate(move |_| ui.activate_selected(PasteFmt::Original));

        for (i, b) in self.filter_btns.iter().enumerate() {
            let ui = self.clone();
            b.connect_toggled(move |b| {
                if b.is_active() {
                    ui.filter.set(FILTERS[i].0);
                    ui.on_filter_changed();
                }
            });
        }

        let ui = self.clone();
        self.scroll.vadjustment().connect_value_changed(move |adj| {
            if adj.value() > 0.0 && adj.value() + adj.page_size() * 2.0 >= adj.upper() {
                let loaded = ui.chips.borrow().len();
                if loaded < ui.row_ids.borrow().len() {
                    ui.append_until(loaded + PAGE);
                    ui.sync_checked();
                }
            }
        });
        let ui = self.clone();
        self.list.set_filter_func(move |r| ui.id_at(r.index()).is_some_and(|id| !ui.hidden.borrow().contains(&id)));
        let ui = self.clone();
        self.list.connect_row_activated(move |_, row| {
            if let Some(id) = ui.id_at(row.index()) {
                ui.clear_selection();
                ui.paste_item(id, PasteFmt::Original, true);
            }
        });

        // Ctrl+клик — выделить по одной, Shift+клик — промежуток (до обычной активации строки)
        let click = gtk4::GestureClick::builder().button(1).build();
        click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let ui = self.clone();
        click.connect_pressed(move |g, _, _, y| {
            let st = g.current_event_state();
            let ctrl = st.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = st.contains(gdk::ModifierType::SHIFT_MASK);
            if !ctrl && !shift {
                return;
            }
            let Some(row) = ui.list.row_at_y(y as i32) else { return };
            g.set_state(gtk4::EventSequenceState::Claimed);
            if shift {
                ui.select_range_to(&row, ctrl);
            } else {
                ui.toggle_check(&row);
            }
        });
        self.list.add_controller(click);

        // подсказки «?» открываются при наведении
        self.hover_popover();

        let [sel_all, sel_paste, sel_merge, sel_pin, sel_del, sel_none] = sel;
        let ui = self.clone();
        sel_none.connect_clicked(move |_| ui.clear_selection());
        let ui = self.clone();
        sel_all.connect_clicked(move |_| ui.check_all_visible());
        let ui = self.clone();
        sel_paste.connect_clicked(move |_| ui.paste_joined());
        let ui = self.clone();
        sel_merge.connect_clicked(move |_| ui.merge_checked());
        let ui = self.clone();
        sel_pin.connect_clicked(move |_| ui.pin_targets());
        let ui = self.clone();
        sel_del.connect_clicked(move |_| ui.delete_ids(ui.targets()));

        let [edit_back, edit_new, edit_paste, edit_save] = edit;
        let ui = self.clone();
        edit_back.connect_clicked(move |_| ui.stack.set_visible_child_name("list"));
        let ui = self.clone();
        edit_save.connect_clicked(move |_| ui.save_edit(false, false));
        let ui = self.clone();
        edit_new.connect_clicked(move |_| ui.save_edit(true, false));
        let ui = self.clone();
        edit_paste.connect_clicked(move |_| ui.save_edit(false, true));

        let [fr_back, fr_apply] = fr;
        let ui = self.clone();
        fr_back.connect_clicked(move |_| ui.stack.set_visible_child_name("list"));
        let ui = self.clone();
        fr_apply.connect_clicked(move |_| ui.apply_replace());
        let ui = self.clone();
        self.fr_with.connect_activate(move |_| ui.apply_replace());

        let ui = self.clone();
        self.toast_undo.connect_clicked(move |_| ui.do_undo());

        // прятать при потере фокуса (только на странице списка)
        let ui = self.clone();
        self.win.connect_is_active_notify(move |w| {
            if w.is_active() {
                ui.was_active.set(true);
                return;
            }
            ui.session.set(ui.session.get() + 1);
            if !ui.was_active.get() || !ui.cfg.borrow().hide_on_focus_out {
                return;
            }
            let ui2 = ui.clone();
            glib::timeout_add_local_once(Duration::from_millis(150), move || {
                let page = ui2.stack.visible_child_name().unwrap_or_default();
                if ui2.win.is_visible()
                    && !ui2.win.is_active()
                    && !ui2.dialog_open.get()
                    && page == "list"
                {
                    ui2.hide();
                }
            });
        });

        let key = gtk4::EventControllerKey::new();
        key.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let ui = self.clone();
        key.connect_key_pressed(move |_, k, code, m| ui.on_key(k, code, m));
        self.win.add_controller(key);
    }

    fn install_actions(self: &Rc<Self>) {
        let add = |name: &str, f: Box<dyn Fn(String)>| {
            let a = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            a.connect_activate(move |_, p| f(parse_target(p)));
            self.win.add_action(&a);
        };
        let ui = self.clone();
        add(
            "paste-as",
            Box::new(move |t| {
                let (id, f) = t.split_once('|').unwrap_or(("", ""));
                let Ok(id) = id.parse() else { return };
                if let Some(action) = f.strip_prefix("file-") {
                    ui.paste_content(id, action);
                } else if let Some(f) = PasteFmt::from_id(f) {
                    ui.paste_item(id, f, true);
                }
            }),
        );
        let ui = self.clone();
        add(
            "copy",
            Box::new(move |t| {
                if let Ok(id) = t.parse() {
                    ui.paste_item(id, PasteFmt::Original, false);
                }
            }),
        );
        let ui = self.clone();
        add(
            "edit",
            Box::new(move |t| {
                if let Ok(id) = t.parse() {
                    ui.open_editor(id);
                }
            }),
        );
        let ui = self.clone();
        add(
            "pin",
            Box::new(move |t| {
                if let Ok(id) = t.parse() {
                    ui.toggle_pin(id);
                }
            }),
        );
        let ui = self.clone();
        add(
            "delete",
            Box::new(move |t| {
                if let Ok(id) = t.parse() {
                    ui.delete_ids(vec![id]);
                }
            }),
        );
        let ui = self.clone();
        add(
            "save",
            Box::new(move |t| {
                if let Ok(id) = t.parse() {
                    ui.save_to_file(id);
                }
            }),
        );
        let ui = self.clone();
        add(
            "ocr",
            Box::new(move |t| {
                let (id, mode) = match t.split_once(':') {
                    Some((id, "edit")) => (id, Ocr::Edit),
                    _ => (t.as_str(), Ocr::Paste),
                };
                if let Ok(id) = id.parse() {
                    ui.ocr_item(id, mode);
                }
            }),
        );
        let ui = self.clone();
        add(
            "edit-op",
            Box::new(move |t| {
                if let Some(op) = EditOp::from_id(&t) {
                    ui.apply_op(op);
                }
            }),
        );

        let simple = |name: &str, f: Box<dyn Fn()>| {
            let a = gio::SimpleAction::new(name, None);
            a.connect_activate(move |_, _| f());
            self.win.add_action(&a);
        };
        let ui = self.clone();
        simple("clear", Box::new(move || ui.clear()));
        let ui = self.clone();
        simple("replace", Box::new(move || ui.open_replace()));
        let ui = self.clone();
        simple("settings", Box::new(move || ui.show("settings")));

    }

    fn on_key(self: &Rc<Self>, k: gdk::Key, code: u32, m: gdk::ModifierType) -> glib::Propagation {
        use gdk::Key;
        // буква в латинской раскладке: сочетания работают и при русской (Ctrl+Е = Ctrl+E)
        let latin = WidgetExt::display(&self.win)
            .translate_key(code, gdk::ModifierType::empty(), 0)
            .map(|t| t.0.to_lower())
            .unwrap_or(k.to_lower());
        let ctrl = m.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = m.contains(gdk::ModifierType::SHIFT_MASK);
        let alt = m.contains(gdk::ModifierType::ALT_MASK);
        let page = self.stack.visible_child_name().unwrap_or_default();
        let stop = glib::Propagation::Stop;
        let lower = latin;

        if page != "list" {
            if k == Key::Escape {
                self.stack.set_visible_child_name("list");
                self.search.grab_focus();
                return stop;
            }
            if page == "edit" && ctrl && (lower == Key::s || k == Key::Return || k == Key::KP_Enter) {
                self.save_edit(false, k != Key::s && lower != Key::s);
                return stop;
            }
            return glib::Propagation::Proceed;
        }

        if k == Key::Escape && self.cancel_window_ocr() {
            self.notify("Распознавание отменено");
            return stop;
        }
        let search_empty = self.search.text().is_empty();
        match k {
            Key::Escape => {
                if self.help_btn.popover().map(|p| p.is_visible()).unwrap_or(false) {
                    self.help_btn.popdown();
                } else if !self.checked.borrow().is_empty() {
                    self.clear_selection();
                } else if !search_empty {
                    self.search.set_text("");
                } else {
                    self.hide();
                }
                return stop;
            }
            Key::Return | Key::KP_Enter | Key::ISO_Enter => {
                if ctrl {
                    self.popup_selected_menu();
                } else if !self.checked.borrow().is_empty() {
                    self.paste_joined();
                } else {
                    self.activate_selected(if alt {
                        PasteFmt::ImageLink
                    } else if shift {
                        PasteFmt::Plain
                    } else {
                        PasteFmt::Original
                    });
                }
                return stop;
            }
            Key::Down | Key::Up | Key::Page_Down | Key::Page_Up => {
                let d = match k {
                    Key::Down => 1,
                    Key::Up => -1,
                    Key::Page_Down => 6,
                    _ => -6,
                };
                if shift {
                    // Shift+стрелки — расширить выделение от якоря
                    if self.anchor.get().is_none() {
                        self.anchor.set(self.selected_id());
                    }
                    self.move_selection(d);
                    if let Some(row) = self.list.selected_row() {
                        self.select_range_to(&row, false);
                    }
                    return stop;
                }
                return self.move_selection(d);
            }
            // ← → — вкладки (пока в поиске пусто; иначе стрелки двигают курсор в тексте)
            Key::Left | Key::Right if search_empty && !ctrl && !alt => {
                self.cycle_filter(if k == Key::Left { -1 } else { 1 });
                return stop;
            }
            Key::Delete | Key::KP_Delete
                if search_empty || ctrl || !self.checked.borrow().is_empty() =>
            {
                if ctrl && shift {
                    self.clear();
                } else {
                    self.delete_ids(self.targets());
                }
                return stop;
            }
            Key::Menu => {
                self.popup_selected_menu();
                return stop;
            }
            Key::F10 if shift => {
                self.popup_selected_menu();
                return stop;
            }
            Key::space if ctrl => {
                if let Some(row) = self.list.selected_row() {
                    self.toggle_check(&row);
                }
                return stop;
            }
            _ => {}
        }
        if alt && lower == Key::v {
            self.ocr_selected(if ctrl { Ocr::Edit } else { Ocr::Paste });
            return stop;
        }
        if alt && let Some(d) = k.to_unicode().and_then(|c| c.to_digit(10)) {
            if d >= 1 {
                let visible: Vec<i64> = self.visible_ids();
                if let Some(&id) = visible.get(d as usize - 1) {
                    self.paste_item(id, PasteFmt::Original, true);
                }
            }
            return stop;
        }
        if ctrl {
            // кириллица на тех же клавишах: е=t, у=e … сверяем по коду клавиши через латиницу
            match lower {
                Key::e => self.selected_id().map(|id| self.open_editor(id)),
                Key::p => Some(self.pin_targets()),
                Key::f => Some({
                    self.search.grab_focus();
                }),
                Key::z => Some(self.do_undo()),
                Key::comma => Some(self.show("settings")),
                Key::h => Some(self.open_replace()),
                Key::a if search_empty || !self.search.has_focus() => Some(self.check_all_visible()),
                Key::c if self.search.selection_bounds().is_none() => {
                    self.selected_id().map(|id| self.paste_item(id, PasteFmt::Original, false))
                }
                Key::Tab | Key::ISO_Left_Tab => Some(self.cycle_filter(if shift { -1 } else { 1 })),
                _ => return glib::Propagation::Proceed,
            };
            return stop;
        }
        glib::Propagation::Proceed
    }

    // ---------------- список ----------------

    fn refresh(self: &Rc<Self>) {
        self.reload(None);
    }

    fn reload(self: &Rc<Self>, added: Option<i64>) {
        let keep = self.selected_id();
        let (items, ids) = match commands::refresh(
            &self.store, self.cfg.borrow().pinned_on_top, &mut self.checked.borrow_mut(),
        ) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("copyboard: {e}");
                return;
            }
        };
        self.textures.borrow_mut().retain(|id, _| ids.contains(id));
        *self.items.borrow_mut() = items;
        self.dirty.set(false);
        self.render(keep, added, !self.win.is_visible());
    }

    fn append_until(self: &Rc<Self>, end: usize) {
        let start = self.chips.borrow().len();
        for &id in self.row_ids.borrow().iter().take(end).skip(start) {
            let Some(item) = self.item(id) else { break };
            let row = self.build_row(&item);
            self.list.append(&row);
        }
    }

    fn render(self: &Rc<Self>, keep: Option<i64>, added: Option<i64>, reset: bool) {
        let hits = match self.store.matches(&self.query.borrow()) {
            Ok(hits) => hits,
            Err(e) => return self.notify(&format!("Ошибка поиска: {e}")),
        };
        let small = self.items.borrow().len() <= SMALL;
        let mut hidden = std::collections::HashSet::new();
        let ids: Vec<_> = self.items.borrow().iter().filter(|i| {
            let kind = match self.filter.get() {
                Filter::All => true,
                Filter::Text => i.kind == Kind::Text,
                Filter::Images => i.kind == Kind::Image,
                Filter::Files => i.kind == Kind::Files,
                Filter::Pinned => i.pinned,
            };
            let visible = kind && hits.as_ref().is_none_or(|set| set.contains(&i.id));
            if small && !visible { hidden.insert(i.id); }
            small || visible
        }).map(|i| i.id).collect();
        self.hidden.replace(hidden);
        let selected = keep.filter(|id| !self.hidden.borrow().contains(id)).and_then(|id| ids.iter().position(|&i| i == id));
        let loaded = self.chips.borrow().len();
        let old = self.row_ids.replace(ids);
        let adj = self.scroll.vadjustment();
        let top = self.list.row_at_y(adj.value() as i32);
        let anchor = top.filter(|_| adj.value() > 0.0).and_then(|r| Some((*old.get(r.index() as usize)?, r.compute_bounds(&self.list)?.y() as f64 - adj.value())));
        // Частый случай: новая копия перед неизменившимися карточками.
        let prepend = added.filter(|id| loaded > 0 && {
            let ids = self.row_ids.borrow();
            ids.first() == Some(id) && !old.contains(id)
                && ids.get(1..=loaded) == old.get(..loaded)
        });
        if reset && small && old == *self.row_ids.borrow() && loaded == old.len() && self.win.is_visible() {
            self.list.invalidate_filter();
        } else if let Some(it) = prepend.and_then(|id| self.item(id)) {
            let row = self.build_row(&it);
            self.chips.borrow_mut().rotate_right(1);
            self.list.prepend(&row);
            if !small && loaded >= PAGE && selected != Some(loaded)
                && let Some(last) = self.list.row_at_index(loaded as i32)
            {
                self.list.remove(&last);
                self.chips.borrow_mut().pop();
            }
        } else {
            self.list.remove_all();
            self.chips.borrow_mut().clear();
            let end = if small { SMALL } else if reset { PAGE } else { loaded.max(PAGE).max(selected.unwrap_or(0)+1) };
            self.append_until(end);
        }
        if let Some(row) = selected.and_then(|n| self.list.row_at_index(n as i32)) {
            self.list.select_row(Some(&row));
        } else {
            self.select_first();
        }
        self.sync_checked();
        if !reset && let Some((id, offset)) = anchor
            && let Some(pos) = self.row_ids.borrow().iter().position(|&i| i == id)
            && let Some(row) = self.list.row_at_index(pos as i32) {
            let allocated = Cell::new(false);
            self.list.add_tick_callback(move |list, _| {
                if !allocated.replace(true) {
                    list.queue_draw();
                    return glib::ControlFlow::Continue;
                }
                if row.parent().is_some() && let Some(b) = row.compute_bounds(list) {
                    adj.set_value(b.y() as f64 - offset);
                }
                glib::ControlFlow::Break
            });
        }
    }

    fn build_row(self: &Rc<Self>, it: &Item) -> gtk4::ListBoxRow {
        let cfg = self.cfg.borrow();
        let row = gtk4::ListBoxRow::new();
        row.add_css_class("card");
        if it.pinned {
            row.add_css_class("pinned");
        }
        let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 9);

        let id = it.id;
        // тип записи: цветная полоска слева, значок у первой строки (или в подписи), либо плитка
        let (icon, kind_class, tip) = match it.kind {
            Kind::Text if it.html.is_some() => ("text-x-generic-symbolic", "k-text", "Текст с оформлением"),
            Kind::Text => ("text-x-generic-symbolic", "k-text", "Текст"),
            Kind::Image => ("insert-image-symbolic", "k-image", "Картинка"),
            Kind::Files => ("folder-symbolic", "k-files", "Файлы"),
        };
        row.add_css_class(kind_class);
        let ks = cfg.kind_style;
        let chip_img = gtk4::Image::from_icon_name(icon);
        if ks.stripe() {
            let stripe = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            stripe.add_css_class("stripe");
            stripe.set_tooltip_text(Some(tip));
            hbox.append(&stripe);
        }
        if ks == KindStyle::Tile {
            // прежний вид: плитка со значком
            let chip = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            chip.add_css_class("chip");
            chip.set_valign(gtk4::Align::Start);
            chip.set_tooltip_text(Some(&format!("{tip} · Ctrl+клик — выделить")));
            chip_img.set_halign(gtk4::Align::Center);
            chip_img.set_hexpand(true);
            chip_img.set_vexpand(true);
            chip.append(&chip_img);
            hbox.append(&chip);
        } else {
            chip_img.add_css_class("kind-icon");
            chip_img.set_tooltip_text(Some(&format!("{tip} · Ctrl+клик — выделить")));
            if ks.icon() && cfg.kind_icon_pos == IconPos::Top {
                // высота как у первой строки — значок встаёт вровень с ней
                let top = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                top.add_css_class("kind-top");
                top.set_valign(gtk4::Align::Start);
                chip_img.set_vexpand(true);
                chip_img.set_valign(gtk4::Align::Center);
                top.append(&chip_img);
                hbox.append(&top);
            }
        }
        self.chips.borrow_mut().push((chip_img.clone(), icon));

        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        content.set_hexpand(true);
        let detail;
        match it.kind {
            Kind::Text => {
                let lines = cfg.preview_lines.max(1) as usize;
                let preview: String = it
                    .text
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .take(lines)
                    .map(|l| l.chars().take(300).collect::<String>().replace('\t', "    "))
                    .collect::<Vec<_>>()
                    .join("\n");
                let l = gtk4::Label::builder()
                    .label(&preview)
                    .xalign(0.0)
                    .wrap(true)
                    .wrap_mode(pango::WrapMode::WordChar)
                    .lines(lines as i32)
                    .ellipsize(pango::EllipsizeMode::End)
                    .max_width_chars(30)
                    .build();
                if cfg.mono_items {
                    l.add_css_class("mono");
                }
                content.append(&l);
                let n = it.text.lines().count().max(1) as i64;
                let chars = it.text.chars().count() as i64;
                detail = if n > 1 {
                    format!("{n} {}", fmt::plural(n, "строка", "строки", "строк"))
                } else {
                    format!("{chars} {}", fmt::plural(chars, "символ", "символа", "символов"))
                };
            }
            Kind::Image => {
                if let Some(tex) = self.texture(it, cfg.thumb_height, cfg.width - 80) {
                    let pic = gtk4::Picture::for_paintable(&tex);
                    pic.set_can_shrink(false);
                    pic.set_halign(gtk4::Align::Start);
                    pic.add_css_class("thumb");
                    content.append(&pic);
                } else {
                    content.append(&label("Картинка", &["dimmed"]));
                }
                let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
                let second = if cfg.image_link_button {
                    ("Ссылка", "Alt+Enter", Some(PasteFmt::ImageLink))
                } else {
                    ("Текст", "Alt+V", None)
                };
                for (title, shortcut, format) in [
                    ("Путь", "Shift+Enter", Some(PasteFmt::ImagePath)),
                    second,
                ] {
                    let button = gtk4::Button::with_label(title);
                    if cfg.width >= 500 {
                        button.set_label(&format!("{title}  {shortcut}"));
                    }
                    button.add_css_class("image-action");
                    if let Some(f) = format {
                        button.set_tooltip_text(Some(f.label()));
                        button.set_action_name(Some("win.paste-as"));
                        button.set_action_target_value(Some(&format!("{id}|{}", f.id()).to_variant()));
                    } else {
                        button.set_tooltip_text(Some("Распознать и вставить текст с картинки (Alt+V)"));
                        button.set_action_name(Some("win.ocr"));
                        button.set_action_target_value(Some(&id.to_string().to_variant()));
                    }
                    actions.append(&button);
                }
                content.append(&actions);
                detail = format!("{}×{} · {}", it.width, it.height, fmt::human_size(it.size));
            }
            Kind::Files => {
                for u in it.uris.iter().take(4) {
                    let p = store::uri_to_path(u);
                    let name = std::path::Path::new(&p)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or(p.clone());
                    let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
                    let is_dir = std::path::Path::new(&p).is_dir();
                    let icon = gtk4::Image::from_icon_name(if is_dir {
                        "folder-symbolic"
                    } else {
                        "text-x-generic-symbolic"
                    });
                    icon.add_css_class("kind");
                    line.append(&icon);
                    let l = label(&name, &[]);
                    l.set_ellipsize(pango::EllipsizeMode::Middle);
                    l.set_tooltip_text(Some(&p));
                    line.append(&l);
                    content.append(&line);
                }
                let n = it.uris.len() as i64;
                if n > 4 {
                    content.append(&label(&format!("… и ещё {}", n - 4), &["dimmed"]));
                }
                let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
                let add = |title: &str, hint: &str, action: &str| {
                    let button = gtk4::Button::with_label(title);
                    button.add_css_class("image-action");
                    button.set_tooltip_text(Some(hint));
                    button.set_action_name(Some("win.paste-as"));
                    button.set_action_target_value(Some(&format!("{id}|{action}").to_variant()));
                    actions.append(&button);
                };
                let formats = file_content::available(&it.uris);
                if formats.is_empty() || cfg.width >= 540 {
                    add(if n == 1 { "Путь" } else { "Пути" }, "Пути текстом (Shift+Enter)", "paths");
                }
                if formats.is_empty() {
                    add(if n == 1 { "Имя" } else { "Имена" }, "Только имена файлов", "names");
                }
                for a in formats.iter().filter(|a| a.quick) {
                    add(a.title, a.hint, &format!("file-{}", a.mode.id()));
                }
                content.append(&actions);
                let dir = it
                    .uris
                    .first()
                    .map(|u| store::uri_to_path(u))
                    .and_then(|p| {
                        std::path::Path::new(&p).parent().map(|d| d.to_string_lossy().into_owned())
                    })
                    .unwrap_or_default();
                detail = format!("{n} {} · {dir}", fmt::plural(n, "файл", "файла", "файлов"));
            }
        }
        if cfg.show_meta {
            let mut meta = vec![ago(it.created)];
            if !it.source.is_empty() {
                meta.push(it.source.clone());
            }
            meta.push(detail);
            let meta_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
            if ks.icon() && cfg.kind_icon_pos == IconPos::Meta {
                meta_box.append(&chip_img);
            }
            if it.pinned {
                let mark = gtk4::Image::from_icon_name("cb-pin-symbolic");
                mark.add_css_class("pin-mark");
                mark.set_tooltip_text(Some("Закреплено"));
                meta_box.append(&mark);
            }
            let ml = label(&meta.join(" · "), &["meta"]);
            ml.set_ellipsize(pango::EllipsizeMode::End);
            meta_box.append(&ml);
            content.append(&meta_box);
        }
        hbox.append(&content);

        // колонка кнопок справа: выбранные в настройках кнопки и «⋮» — всё меню записи
        let column = gtk4::Box::new(
            if cfg.column_layout == ColumnLayout::Vertical {
                gtk4::Orientation::Vertical
            } else {
                gtk4::Orientation::Horizontal
            },
            0,
        );
        column.add_css_class("side-actions");
        column.set_valign(gtk4::Align::Start);
        // пока открыто меню кнопки, колонка не гаснет (при «только при наведении»)
        let keep_open = |mb: &gtk4::MenuButton| {
            let row_w = row.downgrade();
            mb.connect_active_notify(move |mb| {
                if let Some(r) = row_w.upgrade() {
                    if mb.is_active() {
                        r.add_css_class("menu-open");
                    } else {
                        r.remove_css_class("menu-open");
                    }
                }
            });
        };
        if cfg.col_pin {
            let pin = icon_button(
                "cb-pin-symbolic",
                if it.pinned { "Открепить (Ctrl+P)" } else { "Закрепить (Ctrl+P)" },
            );
            pin.set_action_name(Some("win.pin"));
            pin.set_action_target_value(Some(&id.to_string().to_variant()));
            if it.pinned {
                pin.add_css_class("on");
            }
            column.append(&pin);
        }
        if cfg.col_edit && it.kind != Kind::Image {
            let edit = icon_button("cb-edit-symbolic", "Изменить (Ctrl+E)");
            edit.set_action_name(Some("win.edit"));
            edit.set_action_target_value(Some(&id.to_string().to_variant()));
            column.append(&edit);
        }
        if cfg.col_paste {
            let formats = gtk4::MenuButton::builder()
                .icon_name("edit-paste-symbolic")
                .tooltip_text("Вставить как… (Ctrl+Enter)")
                .build();
            let ui = self.clone();
            formats.set_create_popup_func(move |mb| {
                if let Some(it) = ui.item(id) {
                    mb.set_menu_model(Some(&ui.paste_menu(&it)));
                }
            });
            keep_open(&formats);
            column.append(&formats);
        }
        if cfg.col_delete && !it.pinned {
            let del = icon_button("window-close-symbolic", "Удалить (Del)");
            del.set_action_name(Some("win.delete"));
            del.set_action_target_value(Some(&id.to_string().to_variant()));
            column.append(&del);
        }
        if cfg.col_menu {
            let menu = gtk4::MenuButton::builder()
                .icon_name("view-more-symbolic")
                .tooltip_text("Меню записи (ПКМ)")
                .build();
            let ui = self.clone();
            menu.set_create_popup_func(move |mb| {
                if let Some(it) = ui.item(id) {
                    mb.set_menu_model(Some(&ui.item_menu(&it)));
                }
            });
            keep_open(&menu);
            column.append(&menu);
        }
        if cfg.column_on_hover {
            row.add_css_class("col-hover");
        }
        if column.first_child().is_some() {
            hbox.append(&column);
        }
        // обёртка для анимации удаления (схлопывание по высоте)
        let rev = gtk4::Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideUp)
            .transition_duration(170)
            .reveal_child(true)
            .child(&hbox)
            .build();
        row.set_child(Some(&rev));

        // правая кнопка — меню записи
        let click = gtk4::GestureClick::builder().button(3).build();
        let ui = self.clone();
        let row_w = row.downgrade();
        click.connect_pressed(move |_, _, x, y| {
            if let Some(r) = row_w.upgrade() {
                ui.list.select_row(Some(&r));
                ui.popup_menu(&r, id, Some((x, y)));
            }
        });
        row.add_controller(click);

        let drag = gtk4::DragSource::new();
        drag.set_actions(gdk::DragAction::COPY);
        let ui = self.clone();
        drag.connect_prepare(move |source, _, _| {
            let items = if ui.checked.borrow().contains(&id) {
                ui.checked_items()?
            } else {
                vec![ui.item(id)?]
            };
            if items.len() == 1 && items[0].kind == Kind::Text {
                let it = &items[0];
                return Some(clip::provider_text(&it.text, it.html.as_deref()));
            }
            source.set_icon(ui.textures.borrow().get(&id), 8, 8);
            let sep = ui.cfg.borrow().separator();
            if items.iter().any(|i| i.kind == Kind::Image) {
                Some(export::drag(items, sep))
            } else {
                export::group(&items, &sep, false, false, &HashMap::new()).ok()
            }
        });
        row.add_controller(drag);
        row
    }

    /// Миниатюра нужного размера (кэш по id).
    fn texture(&self, it: &Item, max_h: i32, max_w: i32) -> Option<gdk::Texture> {
        if let Some(t) = self.textures.borrow().get(&it.id) {
            return Some(t.clone());
        }
        let img = clip::decode_png(it.thumb.as_deref()?).ok()?;
        let (w, h) = (img.width() as f64, img.height() as f64);
        let scale = (max_h.max(32) as f64 / h).min(max_w.max(64) as f64 / w).min(1.0);
        let (tw, th) = (((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1));
        let rgba = img.resize_exact(tw, th, image::imageops::FilterType::Triangle).to_rgba8();
        let tex: gdk::Texture = gdk::MemoryTexture::new(
            tw as i32,
            th as i32,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(rgba.into_raw()),
            tw as usize * 4,
        )
        .upcast();
        let mut cache = self.textures.borrow_mut();
        let bytes = |t: &gdk::Texture| t.width() as usize * t.height() as usize * 4;
        let mut used = bytes(&tex) + cache.values().map(bytes).sum::<usize>();
        while used > 8 * 1024 * 1024 {
            let Some(&key) = cache.keys().next() else { break };
            used -= bytes(&cache.remove(&key).unwrap());
        }
        if used <= 8 * 1024 * 1024 { cache.insert(it.id, tex.clone()); }
        Some(tex)
    }

    /// Только форматы вставки (кнопка «Вставить как…»).
    fn paste_menu(&self, it: &Item) -> gio::Menu {
        let menu = gio::Menu::new();
        menu.append_section(Some("Вставить"), &self.paste_section(it));
        menu
    }

    fn paste_section(&self, it: &Item) -> gio::Menu {
        let paste = gio::Menu::new();
        for f in PasteFmt::for_kind(it.kind, it.html.is_some()) {
            let mi = gio::MenuItem::new(Some(f.label()), None);
            mi.set_action_and_target_value(
                Some("win.paste-as"),
                Some(&format!("{}|{}", it.id, f.id()).to_variant()),
            );
            paste.append_item(&mi);
        }
        for a in file_content::available(&it.uris) {
            let mi = gio::MenuItem::new(Some(a.hint), None);
            mi.set_action_and_target_value(
                Some("win.paste-as"),
                Some(&format!("{}|file-{}", it.id, a.mode.id()).to_variant()),
            );
            paste.append_item(&mi);
        }
        if it.kind == Kind::Image {
            let mi = gio::MenuItem::new(Some("Текст с картинки (Alt+V)"), None);
            mi.set_action_and_target_value(Some("win.ocr"), Some(&it.id.to_string().to_variant()));
            paste.append_item(&mi);
            let mi = gio::MenuItem::new(Some("Текст с картинки — в буфер и править (Ctrl+Alt+V)"), None);
            mi.set_action_and_target_value(Some("win.ocr"), Some(&format!("{}:edit", it.id).to_variant()));
            paste.append_item(&mi);
        }
        paste
    }

    fn item_menu(&self, it: &Item) -> gio::Menu {
        let id = it.id.to_string();
        let menu = gio::Menu::new();
        menu.append_section(Some("Вставить"), &self.paste_section(it));
        let other = gio::Menu::new();
        let add = |m: &gio::Menu, text: &str, action: &str| {
            let mi = gio::MenuItem::new(Some(text), None);
            mi.set_action_and_target_value(Some(action), Some(&id.to_variant()));
            m.append_item(&mi);
        };
        add(&other, "Скопировать, не вставляя", "win.copy");
        if it.kind != Kind::Image {
            add(&other, "Изменить…", "win.edit");
        }
        add(&other, if it.pinned { "Открепить" } else { "Закрепить" }, "win.pin");
        add(&other, "Сохранить в файл…", "win.save");
        menu.append_section(None, &other);
        if !it.pinned {
            let del = gio::Menu::new();
            add(&del, "Удалить", "win.delete");
            menu.append_section(None, &del);
        }
        menu
    }

    fn popup_menu(&self, row: &gtk4::ListBoxRow, id: i64, at: Option<(f64, f64)>) {
        let Some(it) = self.item(id) else { return };
        let pop = gtk4::PopoverMenu::from_model(Some(&self.item_menu(&it)));
        pop.set_parent(row);
        pop.set_has_arrow(false);
        let (x, y) = at.unwrap_or((row.width() as f64 - 40.0, 20.0));
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }

    fn popup_selected_menu(&self) {
        if let Some(row) = self.list.selected_row()
            && let Some(id) = self.id_at(row.index())
        {
            self.popup_menu(&row, id, None);
        }
    }

    fn on_filter_changed(self: &Rc<Self>) {
        self.render(self.selected_id(), None, true);
        self.scroll.vadjustment().set_value(0.0);
    }

    fn cycle_filter(&self, d: i32) {
        let i = FILTERS.iter().position(|f| f.0 == self.filter.get()).unwrap_or(0) as i32;
        let n = FILTERS.len() as i32;
        self.filter_btns[((i + d).rem_euclid(n)) as usize].set_active(true);
    }

    fn visible_rows(&self) -> Vec<gtk4::ListBoxRow> {
        let mut v = Vec::new();
        let mut i = 0;
        while let Some(r) = self.list.row_at_index(i) {
            if r.is_child_visible() {
                v.push(r);
            }
            i += 1;
        }
        v
    }

    fn visible_ids(&self) -> Vec<i64> {
        self.row_ids.borrow().iter().copied().filter(|id| !self.hidden.borrow().contains(id)).collect()
    }

    fn select_first(&self) {
        match self.visible_rows().first() {
            Some(r) => self.list.select_row(Some(r)),
            None => self.list.unselect_all(),
        }
    }

    fn move_selection(self: &Rc<Self>, delta: i32) -> glib::Propagation {
        if let Some(row) = self.list.selected_row()
            && row.index()+delta >= self.chips.borrow().len() as i32 {
            let loaded = self.chips.borrow().len();
            self.append_until(loaded + PAGE);
            self.sync_checked();
        }
        let rows = self.visible_rows();
        if rows.is_empty() {
            return glib::Propagation::Stop;
        }
        let cur = self
            .list
            .selected_row()
            .and_then(|s| rows.iter().position(|r| r == &s))
            .map(|p| p as i32)
            .unwrap_or(-1);
        let next = (cur + delta).clamp(0, rows.len() as i32 - 1) as usize;
        let row = &rows[next];
        self.list.select_row(Some(row));
        self.scroll_to(row);
        glib::Propagation::Stop
    }

    fn scroll_to(&self, row: &gtk4::ListBoxRow) {
        let Some(b) = row.compute_bounds(&self.list) else { return };
        let adj = self.scroll.vadjustment();
        let (y, h) = (b.y() as f64, b.height() as f64);
        if y < adj.value() {
            adj.set_value(y - 4.0);
        } else if y + h > adj.value() + adj.page_size() {
            adj.set_value(y + h - adj.page_size() + 4.0);
        }
    }

    fn id_at(&self, idx: i32) -> Option<i64> {
        self.row_ids.borrow().get(idx as usize).copied()
    }

    fn item(&self, id: i64) -> Option<Item> {
        self.store.get(id).unwrap_or_else(|e| {
            eprintln!("copyboard: ошибка чтения записи: {e}");
            None
        })
    }

    fn selected_id(&self) -> Option<i64> {
        self.list
            .selected_row()
            .filter(|r| r.is_child_visible())
            .and_then(|r| self.id_at(r.index()))
    }

    /// Выбранные галочками, иначе — запись под курсором.
    fn targets(&self) -> Vec<i64> {
        let checked: Vec<i64> = self.checked.borrow().iter().copied().collect();
        if !checked.is_empty() {
            return checked;
        }
        self.selected_id().into_iter().collect()
    }

    fn update_counts(&self) {
        let total = self.items.borrow().len() as i64;
        let shown = (self.row_ids.borrow().len() - self.hidden.borrow().len()) as i64;
        let word = fmt::plural(total, "запись", "записи", "записей");
        self.count_label.set_text(&if shown == total {
            format!("{total} {word}")
        } else {
            format!("{shown} из {total}")
        });
        let n = self.checked.borrow().len() as i64;
        self.sel_label.set_text(&format!("Выделено: {n}"));
    }

    /// Подсветить выделенные строки и показать панель действий.
    fn sync_checked(&self) {
        let checked = self.checked.borrow().clone();
        let items = self.row_ids.borrow();
        let chips = self.chips.borrow();
        let mut i = 0;
        while let Some(row) = self.list.row_at_index(i) {
            let on = items.get(i as usize).map(|it| checked.contains(it)).unwrap_or(false);
            if on {
                row.add_css_class("checked");
            } else {
                row.remove_css_class("checked");
            }
            if let Some((img, icon)) = chips.get(i as usize) {
                img.set_icon_name(Some(if on { "object-select-symbolic" } else { icon }));
            }
            i += 1;
        }
        drop(items);
        drop(chips);
        self.sel_bar.set_reveal_child(!checked.is_empty());
        // Не перекрывать повторное нажатие «Объединить» сообщением об ошибке.
        let margin = if checked.is_empty() {
            0
        } else {
            self.sel_bar.child().map_or(0, |w| w.measure(gtk4::Orientation::Vertical, -1).1)
        };
        self.toast.set_margin_bottom(margin);
        self.update_counts();
    }

    fn clear_selection(&self) {
        self.checked.borrow_mut().clear();
        self.anchor.set(None);
        self.sync_checked();
    }

    /// Ctrl+клик: добавить или убрать запись из выделения.
    fn toggle_check(&self, row: &gtk4::ListBoxRow) {
        let Some(id) = self.id_at(row.index()) else { return };
        {
            let mut c = self.checked.borrow_mut();
            if !c.remove(&id) {
                c.insert(id);
            }
        }
        self.anchor.set(Some(id));
        self.list.select_row(Some(row));
        self.sync_checked();
    }

    /// Shift: выделить всё от якоря до строки (с Ctrl — добавить к уже выделенному).
    fn select_range_to(&self, row: &gtk4::ListBoxRow, additive: bool) {
        let rows = self.visible_rows();
        let Some(to) = rows.iter().position(|r| r == row) else { return };
        let anchor_id = self.anchor.get().or_else(|| self.selected_id());
        let from = anchor_id
            .and_then(|a| rows.iter().position(|r| self.id_at(r.index()) == Some(a)))
            .unwrap_or(to);
        let (lo, hi) = (from.min(to), from.max(to));
        {
            let mut c = self.checked.borrow_mut();
            if !additive {
                c.clear();
            }
            for r in &rows[lo..=hi] {
                if let Some(id) = self.id_at(r.index()) {
                    c.insert(id);
                }
            }
        }
        if self.anchor.get().is_none() {
            self.anchor.set(anchor_id);
        }
        self.list.select_row(Some(row));
        self.scroll_to(row);
        self.sync_checked();
    }

    fn check_all_visible(&self) {
        let ids = self.visible_ids();
        let all = {
            let c = self.checked.borrow();
            ids.iter().all(|id| c.contains(id))
        };
        if all {
            self.checked.borrow_mut().clear();
        } else {
            self.checked.borrow_mut().extend(ids);
        }
        self.sync_checked();
    }

    fn pin_targets(self: &Rc<Self>) {
        let ids = self.targets();
        let all_pinned = self.items.borrow().iter().filter(|i| ids.contains(&i.id)).all(|i| i.pinned);
        self.pin(&ids, !all_pinned);
    }

    fn pin(self: &Rc<Self>, ids: &[i64], pinned: bool) {
        match self.store.set_pinned(ids, pinned) {
            Ok(n) => {
                self.refresh();
                let action = if pinned { "Закреплено" } else { "Откреплено" };
                self.notify(&format!("{action}: {n}"));
            }
            Err(e) => self.notify(&format!("Ошибка: {e}")),
        }
    }

    /// «?» в шапке: открыть при наведении, закрыть, когда курсор ушёл и с кнопки, и с подсказки.
    fn hover_popover(self: &Rc<Self>) {
        let Some(pop) = self.help_btn.popover() else { return };
        pop.set_autohide(false);
        let hovered = Rc::new(Cell::new(0u8));
        let watch = |w: &gtk4::Widget, bit: u8| {
            let m = gtk4::EventControllerMotion::new();
            let (h, ui) = (hovered.clone(), self.clone());
            m.connect_enter(move |_, _, _| {
                h.set(h.get() | bit);
                let (h2, ui2) = (h.clone(), ui.clone());
                glib::timeout_add_local_once(Duration::from_millis(250), move || {
                    if h2.get() != 0 && ui2.win.is_visible() {
                        ui2.help_btn.popup();
                    }
                });
            });
            let (h, ui) = (hovered.clone(), self.clone());
            m.connect_leave(move |_| {
                h.set(h.get() & !bit);
                let (h2, ui2) = (h.clone(), ui.clone());
                glib::timeout_add_local_once(Duration::from_millis(300), move || {
                    if h2.get() == 0 {
                        ui2.help_btn.popdown();
                    }
                });
            });
            w.add_controller(m);
        };
        watch(self.help_btn.upcast_ref(), 1);
        watch(pop.upcast_ref(), 2);
    }

    // ---------------- буфер обмена ----------------

    fn update_file_shortcut(&self) {
        let Some(x) = &self.x else { return };
        let target = if self.copied_files.borrow().is_empty() {
            None
        } else {
            x.active_window().filter(|&w| {
                fmt::direct_file_plan(&x.wm_class(w), &self.cfg.borrow()).is_some()
            })
        };
        if self.file_shortcut.get() == target {
            return;
        }
        if let Some(old) = self.file_shortcut.take() {
            let _ = x.file_shortcut(old, false);
        }
        if let Some(w) = target {
            if let Err(err) = x.file_shortcut(w, true) {
                let _ = x.file_shortcut(w, false);
                eprintln!("copyboard: Ctrl+V: {err}");
            } else {
                self.file_shortcut.set(Some(w));
            }
        }
    }

    fn paste_files(self: &Rc<Self>, w: u32) {
        if self.file_shortcut.get() != Some(w) {
            return;
        }
        let pending = self.file_repeats.get();
        self.file_repeats.set(pending.saturating_add(1));
        if pending > 0 || self.file_text.borrow().is_some() {
            return;
        }
        let ui = self.clone();
        let generation = self.capture_gen.get();
        glib::spawn_future_local(async move {
            if let Err(err) = ui.send_files(w, generation).await {
                eprintln!("copyboard: вставка файлов: {err}");
            }
            if generation == ui.capture_gen.get() {
                ui.file_repeats.set(0);
            }
        });
    }

    async fn send_files(&self, w: u32, generation: u64) -> Result<()> {
        let Some(x) = &self.x else { return Ok(()) };
        let Some(display) = gdk::Display::default() else { return Ok(()) };
        let cb = display.clipboard();
        let current = || self.capture_gen.get() == generation
            && self.file_shortcut.get() == Some(w) && x.active_window() == Some(w);
        let owner = self.file_owner.get();
        let deadline = Instant::now() + Duration::from_secs(1);
        while current() && !x.paste_ready()? && Instant::now() < deadline {
            glib::timeout_future(Duration::from_millis(10)).await;
        }
        if !current() || owner == 0 || x.clipboard_owner()? != owner || !x.paste_ready()? {
            return Ok(());
        }
        let uris = self.copied_files.borrow().clone();
        let Some((plan, delay)) = fmt::direct_file_plan(&x.wm_class(w), &self.cfg.borrow()) else {
            return Ok(());
        };
        let shift = plan.keys == PasteKeys::CtrlShiftV;
        let provider = clip::provider_text(&fmt::file_paths(&uris, plan.quote_paths), None);
        *self.file_text.borrow_mut() = Some(provider.clone());
        if !self.set_clipboard(&provider) {
            self.file_text.take();
            anyhow::bail!("не удалось занять буфер");
        }
        let text_owner = match x.clipboard_owner() {
            Ok(owner) => owner,
            Err(err) => {
                self.file_text.take();
                return Err(err);
            }
        };
        let result = async {
            glib::timeout_future(Duration::from_millis(80)).await;
            let mut restore = Instant::now();
            while current() && cb.content().as_ref() == Some(&provider) {
                let n = self.file_repeats.get();
                if n > 0 && x.paste_ready()? {
                    // На время XTest отключаем только перехват собственного Ctrl+V.
                    if !shift {
                        x.file_shortcut(w, false)?;
                        self.file_shortcut.set(None);
                    }
                    let sent = x.send_paste(w, shift, text_owner);
                    self.update_file_shortcut();
                    if !sent? {
                        break;
                    }
                    self.file_repeats.set(n - 1);
                    restore = Instant::now() + delay;
                } else if Instant::now() >= restore && (n == 0 || Instant::now() >= deadline) {
                    break;
                }
                glib::timeout_future(Duration::from_millis(10)).await;
            }
            Ok(())
        }.await;
        if generation == self.capture_gen.get() {
            self.file_text.take();
            if cb.content().as_ref() == Some(&provider) && x.clipboard_owner()? == text_owner
                && !self.set_clipboard(&clip::provider_files(&uris))
            {
                anyhow::bail!("не удалось вернуть список файлов в буфер");
            }
        }
        result
    }

    fn watch_clipboard(self: &Rc<Self>) {
        let Some(display) = gdk::Display::default() else { return };
        let cb = display.clipboard();
        let ui = self.clone();
        cb.connect_changed(move |cb| ui.capture(cb));
        self.capture(&cb);
    }

    fn capture(self: &Rc<Self>, cb: &gdk::Clipboard) {
        if cb.is_local() && self.file_text.borrow().as_ref().is_some_and(|p| cb.content().as_ref() == Some(p)) {
            return;
        }
        self.file_text.take();
        self.file_repeats.set(0);
        let generation = self.capture_gen.get() + 1;
        self.capture_gen.set(generation);
        self.copied_files.borrow_mut().clear();
        self.update_file_shortcut();
        let local = cb.is_local();
        if local {
            if !cb.formats().contain_mime_type("text/uri-list") {
                return;
            }
        } else {
            self.in_clipboard.set(None);
        }
        if self.capture_blocked() || self.pause.waiting() {
            return;
        }
        let mut source = self.x.as_ref().map(|x| x.active_class()).unwrap_or_default();
        if source == "copyboard" {
            source.clear();
        }
        if self.cfg.borrow().is_ignored(&source) {
            return;
        }
        let ui = self.clone();
        let cb = cb.clone();
        glib::spawn_future_local(async move {
            // программы иногда объявляют форматы чуть позже
            glib::timeout_future(Duration::from_millis(30)).await;
            if generation != ui.capture_gen.get() || ui.capture_blocked() {
                return;
            }
            let (want_images, max_mb, thumb_h) = {
                let c = ui.cfg.borrow();
                (c.store_images, c.max_image_mb, c.thumb_height)
            };
            let max_png = (max_mb.clamp(1.0, 500.0) * 1024.0 * 1024.0) as usize;
            let skipped = |why: &str| {
                if generation != ui.capture_gen.get() || ui.capture_blocked() {
                    return;
                }
                let message = format!("Снимок пропущен: {why}");
                ui.history_error(&message);
            };
            let cap = match clip::read(&cb, want_images, max_png).await {
                Ok(Some(cap)) => cap,
                Ok(None) => return,
                Err(e) => return skipped(&e.to_string()),
            };
            if generation != ui.capture_gen.get() || ui.capture_blocked() {
                return;
            }
            let new = match cap {
                Captured::Text { text, html } => NewItem::Text { text, html },
                Captured::Files { uris, copy } => {
                    if copy && uris.iter().all(|u| u.starts_with("file:///")
                        && !store::uri_to_path(u).contains(char::is_control))
                    {
                        ui.file_owner.set(ui.x.as_ref().and_then(|x| x.clipboard_owner().ok()).unwrap_or(0));
                        *ui.copied_files.borrow_mut() = uris.clone();
                        ui.update_file_shortcut();
                    }
                    NewItem::Files { uris }
                }
                Captured::Image { png } => {
                    let res = gio::spawn_blocking(move || {
                        clip::thumbnail(&png, thumb_h as u32).map(|t| (png, t))
                    })
                    .await;
                    match res {
                        Ok(Ok((png, (thumb, width, height)))) => {
                            NewItem::Image { png, thumb, width, height }
                        }
                        Ok(Err(_)) => return skipped("повреждённый PNG или превышен лимит пикселей"),
                        Err(_) => return skipped("ошибка обработки"),
                    }
                }
            };
            if !local && generation == ui.capture_gen.get() && !ui.capture_blocked() {
                let id = match ui.add_history(new, &source) {
                    Ok(id) => id,
                    Err(err) => return ui.history_error(&format!("Запись не сохранена. {err}")),
                };
                if ui.win.is_visible() {
                    ui.reload(Some(id));
                }
            }
        });
    }

    fn add_history(&self, item: NewItem, source: &str) -> Result<i64> {
        let cfg = self.cfg.borrow();
        let (id, _) = self.store.add_limited(item, source, cfg.max_items, i64::from(cfg.history_mib) << 20)?;
        self.dirty.set(true);
        Ok(id)
    }

    fn history_error(self: &Rc<Self>, message: &str) {
        if self.win.is_visible() {
            self.notify(message);
        } else {
            *self.skipped.borrow_mut() = Some(message.to_owned());
        }
    }

    fn set_clipboard(&self, provider: &gdk::ContentProvider) -> bool {
        let Some(display) = gdk::Display::default() else { return false };
        display.clipboard().set_content(Some(provider)).is_ok()
    }

    fn paste_content(self: &Rc<Self>, id: i64, key: &str) {
        let Some(it) = self.item(id) else { return };
        let Some(action) = file_content::available(&it.uris).iter()
            .find(|a| a.mode.id() == key).map(|a| a.mode) else {
            return self.notify("Действие недоступно для этого файла");
        };
        let Some(path) = file_content::local_path(&it.uris) else { return };
        let cfg = self.cfg.borrow();
        let limit = (cfg.max_image_mb.clamp(1.0, 500.0) * 1024.0 * 1024.0) as usize;
        let langs = cfg.ocr_langs.clone();
        drop(cfg);
        let target = self.prev_window.get();
        let generation = self.capture_gen.get();
        let job = if action == Mode::Ocr {
            match self.start_ocr(true) {
                Ok(job) => Some(job),
                Err(reason) => return self.notify(reason),
            }
        } else {
            self.cancel_window_ocr();
            None
        };
        let session = self.session.get() + 1;
        self.session.set(session);
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let worker = job.clone();
            let result = gio::spawn_blocking(move || {
                file_content::read(&path, action, limit, &langs, worker.as_deref())
            }).await;
            if let Some(job) = job {
                ui.ocr.take();
                if job.cancelled() { return; }
            }
            if ui.session.get() != session || ui.capture_gen.get() != generation
                || ui.prev_window.get() != target || !ui.win.is_visible() || !ui.win.is_active()
                || ui.stack.visible_child_name().as_deref() != Some("list")
                || ui.item(id).is_none_or(|current| current.uris != it.uris)
                || ui.x.as_ref().is_some_and(|x| x.active_class() != "copyboard")
            {
                return;
            }
            let data = match result {
                Ok(Ok(data)) => data,
                Ok(Err(e)) => return ui.notify(&e.to_string()),
                Err(_) => return ui.notify("Ошибка обработки файла"),
            };
            let kind = if matches!(data, Content::Png(_)) { Kind::Image } else { Kind::Text };
            let Some(plan) = fmt::paste_plan(
                kind, PasteFmt::Original, true, &ui.prev_class.borrow(), &ui.cfg.borrow(),
            ) else { return };
            let provider = match data {
                Content::Text(out) => clip::provider_text(&out.text, out.html.as_deref()),
                Content::Png(_) if plan.format == PasteFmt::ImagePath => {
                    clip::provider_text(&fmt::file_paths(&it.uris, plan.quote_paths), None)
                }
                Content::Png(bytes) if plan.raw_png => gdk::ContentProvider::for_bytes(
                    "image/png", &glib::Bytes::from_owned(bytes),
                ),
                Content::Png(bytes) => match clip::provider_image(bytes) {
                    Ok(provider) => provider,
                    Err(e) => return ui.notify(&e.to_string()),
                },
            };
            if !ui.set_clipboard(&provider) {
                return ui.notify("Не удалось занять буфер обмена");
            }
            ui.in_clipboard.set(None);
            ui.toast.set_reveal_child(false);
            ui.finish_item(id, plan.keys);
        });
    }

    /// Положить запись в буфер в нужном формате и (если надо) вставить.
    fn paste_item(self: &Rc<Self>, id: i64, f: PasteFmt, paste: bool) {
        let Some(it) = self.item(id) else { return };
        let ui = self.clone();
        glib::spawn_future_local(async move {
            if let Some(keys) = ui.deliver(&it, f, paste, true).await {
                ui.finish_item(id, keys);
            }
        });
    }

    fn finish_item(self: &Rc<Self>, id: i64, keys: PasteKeys) {
        if self.cfg.borrow().move_used_to_top {
            if self.store.touch(id).is_err() {
                self.history_error("Не удалось обновить время записи");
            } else {
                self.dirty.set(true);
            }
        }
        self.finish(keys);
    }

    async fn deliver(self: &Rc<Self>, it: &Item, f: PasteFmt, paste: bool, interactive: bool) -> Option<PasteKeys> {
        let plan = fmt::paste_plan(it.kind, f, paste, &self.prev_class.borrow(), &self.cfg.borrow())?;
        if it.kind != Kind::Image || !matches!(plan.format, PasteFmt::ImageFile | PasteFmt::ImagePath | PasteFmt::ImageLink) {
            return self.copy_item(it, f, paste);
        }
        let paths = match self.paths(std::slice::from_ref(it), interactive).await {
            Ok(paths) => paths,
            Err(e) => { self.notify(&e.to_string()); return None; }
        };
        let path = paths.get(&it.id)?;
        let provider = match plan.format {
            PasteFmt::ImageLink => clip::provider_text(&format!("[Скриншот]({})", store::path_to_uri(path)), None),
            PasteFmt::ImagePath if plan.quote_paths => clip::provider_text(&fmt::shell_quote(path), None),
            PasteFmt::ImagePath => clip::provider_text(path, None),
            _ => clip::provider_files(&[store::path_to_uri(path)]),
        };
        if !self.set_clipboard(&provider) { self.notify("Не удалось занять буфер обмена"); return None; }
        self.in_clipboard.set(Some(it.id));
        Some(plan.keys)
    }

    /// Положить запись в буфер, окно не трогать. `paste` — сейчас будет вставка в прежнее окно.
    fn copy_item(self: &Rc<Self>, it: &Item, f: PasteFmt, paste: bool) -> Option<PasteKeys> {
        let plan = fmt::paste_plan(it.kind, f, paste, &self.prev_class.borrow(), &self.cfg.borrow())?;
        let provider = match commands::prepare(&self.store, it, &plan) {
            Ok(Payload::Text(out)) => clip::provider_text(&out.text, out.html.as_deref()),
            Ok(Payload::Files(uris)) => clip::provider_files(&uris),
            Ok(Payload::Image(png)) if plan.raw_png => gdk::ContentProvider::for_bytes(
                "image/png", &glib::Bytes::from_owned(png),
            ),
            Ok(Payload::Image(png)) => clip::provider_image(png).ok()?,
            Err(e) => {
                self.notify(&format!("Не удалось подготовить вставку: {e}"));
                return None;
            }
        };
        if !self.set_clipboard(&provider) {
            self.toast("Не удалось занять буфер обмена", None);
            return None;
        }
        self.in_clipboard.set(Some(it.id));
        Some(plan.keys)
    }

    fn finish(self: &Rc<Self>, keys: PasteKeys) {
        let target = self.prev_window.get();
        self.hide();
        let (Some(w), Some(x)) = (target, &self.x) else { return };
        if keys == PasteKeys::CopyOnly {
            return;
        }
        let seq = self.paste_seq.get() + 1;
        self.paste_seq.set(seq);
        let generation = self.capture_gen.get();
        let ui = self.clone();
        let x = x.clone();
        let owner = x.clipboard_owner();
        glib::spawn_future_local(async move {
            let send = async {
                let owner = owner?;
                let deadline = Instant::now() + Duration::from_secs(1);
                let mut focused = false;
                if seq != ui.paste_seq.get() || generation != ui.capture_gen.get() {
                    return Ok(false);
                }
                if x.active_class() == "copyboard" && ui.keep_open.is_active() {
                    x.activate(w)?;
                }
                while Instant::now() < deadline {
                    glib::timeout_future(Duration::from_millis(15)).await;
                    if seq != ui.paste_seq.get() || generation != ui.capture_gen.get() {
                        break;
                    }
                    match x.active_window() {
                        Some(active) if active == w => {
                            if focused && x.paste_ready()? {
                                return x.send_paste(w, keys == PasteKeys::CtrlShiftV, owner);
                            }
                            focused = true;
                        }
                        Some(active) if !focused && x.wm_class(active) == "copyboard" => {}
                        None if !focused => {}
                        _ => break,
                    }
                }
                Ok(false)
            }.await;
            if let Err(err) = send {
                eprintln!("copyboard: вставка: {err}");
            }
        });
    }

    fn activate_selected(self: &Rc<Self>, f: PasteFmt) {
        if let Some(id) = self.selected_id() {
            self.paste_item(id, f, true);
        }
    }

    /// Выбранные записи в порядке копирования (старые первыми).
    fn checked_items(&self) -> Option<Vec<Item>> {
        let checked = self.checked.borrow();
        let mut v: Vec<_> = checked.iter().map(|&id| {
            let mut it = self.item(id)?;
            it.thumb = None;
            if checked.len() > 1 { it.html = None; }
            Some(it)
        }).collect::<Option<_>>()?;
        v.sort_by_key(|i| (i.created, i.id));
        Some(v)
    }

    fn paste_joined(self: &Rc<Self>) {
        let Some(items) = self.checked_items() else { return self.notify("Запись недоступна") };
        if items.is_empty() {
            return;
        }
        // Группа снимков экспортируется в файлы, даже если в ней нет текста.
        let Some(plan) = fmt::paste_plan(
            Kind::Files, PasteFmt::Original, true, &self.prev_class.borrow(), &self.cfg.borrow(),
        ) else { return };
        let ui = self.clone();
        let sep = self.cfg.borrow().separator();
        glib::spawn_future_local(async move {
            let result = ui.paths(&items, true).await.and_then(|files| {
                let checked = ui.checked.borrow();
                anyhow::ensure!(checked.len() == items.len() && items.iter().all(|it| checked.contains(&it.id)),
                    "Экспорт отменён — выделение изменилось");
                export::group(&items, &sep, plan.format == PasteFmt::Paths, plan.quote_paths, &files)
            });
            match result {
                Ok(provider) if ui.set_clipboard(&provider) => {
                    ui.in_clipboard.set(None);
                    ui.finish(plan.keys);
                }
                Ok(_) => ui.notify("Не удалось занять буфер обмена"),
                Err(e) => ui.notify(&e.to_string()),
            }
        });
    }

    fn merge_checked(self: &Rc<Self>) {
        let Some(items) = self.checked_items() else { return self.notify("Запись недоступна") };
        if items.iter().any(|it| it.kind == Kind::Image) {
            self.toast("Для картинок выберите «Вставить вместе»", None);
            return;
        }
        let texts: Vec<&str> = items.iter().map(|i| i.text.as_str()).collect();
        if texts.len() < 2 {
            self.toast("Выберите хотя бы две текстовые записи", None);
            return;
        }
        let text = texts.join(&self.cfg.borrow().separator());
        if self.add_history(NewItem::Text { text, html: None }, "copyboard").is_err() {
            return self.notify("Не удалось сохранить объединённую запись");
        }
        self.clear_selection();
        self.refresh();
        self.select_first();
        self.toast(&format!("Объединено записей: {}", texts.len()), None);
    }

    // ---------------- текст с картинок ----------------

    fn start_ocr(self: &Rc<Self>, interactive: bool) -> Result<Arc<Job>, &'static str> {
        if self.ocr.borrow().is_some() {
            return Err("Распознавание уже выполняется");
        }
        let job = Arc::new(Job::default());
        *self.ocr.borrow_mut() = Some((job.clone(), interactive));
        if interactive {
            self.notify("Распознаю текст… Esc — отменить");
        }
        Ok(job)
    }

    fn cancel_window_ocr(&self) -> bool {
        if let Some((job, true)) = self.ocr.borrow().as_ref() {
            job.cancel();
            return true;
        }
        false
    }

    fn stop_ocr(&self) {
        if let Some((job, _)) = self.ocr.borrow().as_ref() {
            job.shutdown();
        }
    }

    /// Alt+V: выделенная картинка, а если выделен не картинка — первая видимая картинка.
    fn ocr_selected(self: &Rc<Self>, mode: Ocr) {
        let images: BTreeSet<_> = self.items.borrow().iter().filter(|i| i.kind == Kind::Image).map(|i| i.id).collect();
        let is_image = |id: i64| images.contains(&id);
        let id = self
            .selected_id()
            .filter(|&id| is_image(id))
            .or_else(|| self.visible_ids().into_iter().find(|&id| is_image(id)));
        match id {
            Some(id) => self.ocr_item(id, mode),
            None => self.toast("В списке нет картинок", None),
        }
    }

    /// Распознать текст (в фоне), добавить его в историю и вставить / скопировать / открыть правку.
    fn ocr_item(self: &Rc<Self>, id: i64, mode: Ocr) {
        let ui = self.clone();
        glib::spawn_future_local(async move {
            if let Err(reason) = ui.run_ocr(id, mode).await {
                ui.notify(reason);
            }
        });
    }

    async fn run_ocr(self: &Rc<Self>, id: i64, mode: Ocr) -> Result<(), &'static str> {
        if self.ocr.borrow().is_some() {
            return Err("Распознавание уже выполняется");
        }
        let png = self.store.image(id).map_err(|_| "ошибка чтения картинки")?
            .ok_or("запись недоступна или это не картинка")?;
        let langs = self.cfg.borrow().ocr_langs.clone();
        let target = self.prev_window.get();
        let session = self.session.get();
        let generation = self.capture_gen.get();
        let job = self.start_ocr(mode != Ocr::Copy)?;
        let worker = job.clone();
        let result = gio::spawn_blocking(move || crate::ocr::recognize(&png, &langs, &worker)).await;
        self.ocr.take();
        if job.cancelled() {
            return if mode == Ocr::Copy { Err("Распознавание отменено") } else { Ok(()) };
        }
        let text = match result {
            Ok(Ok(text)) => text,
            Ok(Err(e)) if mode != Ocr::Copy => {
                if self.session.get() == session { self.notify(&e.to_string()); }
                return Ok(());
            }
            Ok(Err(e)) if e.downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::TimedOut) =>
                return Err("истекло время распознавания"),
            Ok(Err(_)) => return Err("ошибка OCR, проверьте Tesseract и языковые модели"),
            Err(_) => return Err("распознавание прервалось"),
        };
        if text.is_empty() {
            return Err("текст на картинке не найден");
        }
        let new_id = self.add_history(NewItem::Text { text, html: None }, "текст с картинки")
            .map_err(|_| "не удалось сохранить текст в истории")?;
        if self.win.is_visible() {
            self.refresh();
        }
        let current = mode == Ocr::Copy || (session == self.session.get()
            && self.prev_window.get() == target
            && self.win.is_visible() && self.win.is_active()
            && self.stack.visible_child_name().as_deref() == Some("list")
            && self.x.as_ref().is_some_and(|x| x.active_class() == "copyboard"));
        if generation != self.capture_gen.get() || !current {
            return Err("вставка отменена, текст сохранён в истории");
        }
        let it = self.store.get(new_id).map_err(|_| "ошибка чтения истории")?
            .ok_or("запись недоступна")?;
        let keys = self.copy_item(&it, PasteFmt::Original, mode == Ocr::Paste)
            .ok_or("не удалось скопировать текст")?;
        match mode {
            Ocr::Paste => self.finish_item(new_id, keys),
            Ocr::Edit => {
                self.open_editor(new_id);
                self.toast("Текст в буфере. Ctrl+S — сохранить правку и в буфер", None);
            }
            Ocr::Copy => {}
        }
        Ok(())
    }

    // ---------------- удаление и отмена ----------------

    fn delete_ids(self: &Rc<Self>, mut ids: Vec<i64>) {
        if ids.is_empty() {
            return;
        }
        let pinned: BTreeSet<_> = self.items.borrow().iter().filter(|i| i.pinned).map(|i| i.id).collect();
        ids.retain(|id| !pinned.contains(id));
        if ids.is_empty() {
            return self.notify("Сначала открепите запись (Ctrl+P)");
        }
        let idx = self.list.selected_row().map(|r| r.index()).unwrap_or(0);
        let leaving = self.rows_of(&ids);
        let batch = match self.store.delete(&ids) {
            Ok(Some(batch)) => batch,
            Ok(None) => return,
            Err(e) => return self.notify(&format!("Ошибка: {e}")),
        };
        let n = ids.len() as i64;
        let ui = self.clone();
        self.animate_out(leaving, move || {
            ui.refresh();
            // выделить соседнюю запись
            let rows = ui.visible_rows();
            if let Some(r) = rows.iter().find(|r| r.index() >= idx).or(rows.last()) {
                ui.list.select_row(Some(r));
            }
        });
        let msg = if n == 1 {
            "Запись удалена".to_string()
        } else {
            format!("Удалено {n} {}", fmt::plural(n, "запись", "записи", "записей"))
        };
        self.toast(&msg, Some(Undo::Delete(batch)));
    }

    fn clear(self: &Rc<Self>) {
        if let Err(e) = self.try_clear(None) {
            self.notify(&format!("Ошибка: {e}"));
        }
    }

    fn try_clear(self: &Rc<Self>, request: Option<u64>) -> Result<()> {
        let leaving: Vec<gtk4::ListBoxRow> = {
            let pinned: BTreeSet<_> = self.items.borrow().iter().filter(|i| i.pinned).map(|i|i.id).collect();
            self.visible_rows()
                .into_iter()
                .filter(|r| self.id_at(r.index()).is_some_and(|id| !pinned.contains(&id)))
                .collect()
        };
        let result = commands::clear(&self.store, &mut self.checked.borrow_mut(), request)?;
        match result {
            Some((undo, n)) => {
                let ui = self.clone();
                self.animate_out(leaving, move || ui.refresh());
                let n = n as i64;
                self.toast(
                    &format!("Очищено: {n} {}", fmt::plural(n, "запись", "записи", "записей")),
                    Some(undo),
                );
            }
            None => self.notify("Удалять нечего"),
        }
        Ok(())
    }

    /// Строки списка для записей `ids`.
    fn rows_of(&self, ids: &[i64]) -> Vec<gtk4::ListBoxRow> {
        let items = self.row_ids.borrow();
        items
            .iter()
            .enumerate()
            .take(self.chips.borrow().len()).filter(|(_, i)| ids.contains(i))
            .filter_map(|(n, _)| self.list.row_at_index(n as i32))
            .collect()
    }

    /// Удаление: строки уезжают вправо (лесенкой сверху вниз), затем схлопываются; потом `done`.
    fn animate_out(self: &Rc<Self>, rows: Vec<gtk4::ListBoxRow>, done: impl FnOnce() + 'static) {
        if rows.is_empty() || !self.cfg.borrow().animations || !self.win.is_visible() {
            done();
            return;
        }
        const SLIDE: u64 = 190;
        const COLLAPSE: u64 = 170;
        const STEP: u64 = 28;
        // видимые в окне — лесенкой, остальные сразу
        let shown: Vec<_> = rows.into_iter().filter(|r| r.is_child_visible()).collect();
        let mut on_screen = 0u64;
        for r in &shown {
            let delay = if self.row_on_screen(r) {
                on_screen += 1;
                (on_screen - 1).min(12) * STEP
            } else {
                0
            };
            r.set_can_target(false);
            let r = r.clone();
            glib::timeout_add_local_once(Duration::from_millis(delay), move || r.add_css_class("leaving"));
        }
        let slide_end = on_screen.saturating_sub(1).min(12) * STEP + SLIDE;
        let rows2 = shown.clone();
        glib::timeout_add_local_once(Duration::from_millis(slide_end), move || {
            for r in &rows2 {
                r.add_css_class("collapsing");
                if let Some(rev) = r.child().and_downcast::<gtk4::Revealer>() {
                    rev.set_reveal_child(false);
                }
            }
        });
        glib::timeout_add_local_once(Duration::from_millis(slide_end + COLLAPSE + 20), done);
    }

    fn row_on_screen(&self, r: &gtk4::ListBoxRow) -> bool {
        let Some(b) = r.compute_bounds(&self.scroll) else { return false };
        let h = self.scroll.height() as f32;
        b.y() + b.height() > 0.0 && b.y() < h
    }

    fn do_undo(self: &Rc<Self>) {
        let Some(u) = self.undo.borrow_mut().take() else { return };
        match u.apply(&self.store) {
            Ok(n) => {
                self.refresh();
                self.toast(&format!("Отменено: {n}"), None);
            }
            Err(e) => self.toast(&format!("Ошибка отмены: {e}"), Some(u)),
        }
    }

    fn toast(self: &Rc<Self>, msg: &str, undo: Option<Undo>) {
        *self.undo.borrow_mut() = undo;
        self.notify(msg);
    }

    fn notify(self: &Rc<Self>, msg: &str) {
        self.toast_label.set_text(msg);
        self.toast_undo.set_visible(self.undo.borrow().is_some());
        self.toast.set_reveal_child(true);
        if let Some(t) = self.toast_timer.borrow_mut().take() {
            t.remove();
        }
        let ui = self.clone();
        let t = glib::timeout_add_local_once(Duration::from_secs(6), move || {
            ui.toast_timer.borrow_mut().take();
            ui.toast.set_reveal_child(false);
        });
        *self.toast_timer.borrow_mut() = Some(t);
    }

    // ---------------- правка ----------------

    fn toggle_pin(self: &Rc<Self>, id: i64) {
        let pinned = self.item(id).map(|i| i.pinned).unwrap_or(false);
        self.pin(&[id], !pinned);
    }

    fn open_editor(&self, id: i64) {
        let Some(it) = self.item(id) else { return };
        if it.kind == Kind::Image {
            return;
        }
        self.toast.set_reveal_child(false);
        self.edit_error.set_visible(false);
        self.editing.set(Some(id));
        self.edit_title.set_text(if it.kind == Kind::Files {
            "Правка: файлы (путь на строке)"
        } else {
            "Правка записи"
        });
        self.editor.set_monospace(self.cfg.borrow().mono_items);
        self.editor.buffer().set_text(&it.text);
        self.stack.set_visible_child_name("edit");
        self.editor.grab_focus();
        let buf = self.editor.buffer();
        buf.place_cursor(&buf.start_iter());
    }

    fn save_edit(self: &Rc<Self>, as_new: bool, paste: bool) {
        let Some(id) = self.editing.get() else { return };
        let fail = |msg: &str| {
            self.edit_error.set_text(msg);
            self.edit_error.set_visible(true);
            self.editor.grab_focus();
        };
        let Some(it) = self.item(id) else { return fail("Запись недоступна") };
        let buf = self.editor.buffer();
        let text = buf.text(&buf.start_iter(), &buf.end_iter(), false).to_string();
        let new_id = if as_new {
            let new = match it.kind {
                Kind::Files => NewItem::Files {
                    uris: text.lines().map(str::trim).filter(|l| !l.is_empty()).map(store::path_to_uri).collect(),
                },
                _ => NewItem::Text { text: text.clone(), html: None },
            };
            self.add_history(new, "copyboard")
        } else if text != it.text {
            let r = match it.kind {
                Kind::Files => self.store.set_files(id, &text),
                _ => self.store.set_text(id, &text, None),
            };
            r.map(|_| id)
        } else {
            Ok(id)
        };
        let nid = match new_id {
            Ok(id) => id,
            Err(_) => return fail("Не удалось сохранить запись"),
        };
        self.refresh();
        self.stack.set_visible_child_name("list");
        if paste {
            self.paste_item(nid, PasteFmt::Original, true);
        } else if !as_new && self.in_clipboard.get() == Some(nid) {
            // правили то, что лежит в буфере — обновить и буфер
            if let Some(it) = self.item(nid) {
                self.copy_item(&it, PasteFmt::Original, false);
            }
            self.toast("Сохранено и скопировано в буфер", None);
        } else {
            self.toast(if as_new { "Сохранено как новая запись" } else { "Сохранено" }, None);
        }
    }

    /// Массовая правка: выбранные галочками или текущая запись.
    fn apply_op(self: &Rc<Self>, op: EditOp) {
        let ids = self.targets();
        let mut old = Vec::new();
        let mut edits = Vec::new();
        for entry in self.items.borrow().iter().filter(|i| ids.contains(&i.id) && i.kind == Kind::Text) {
            let Some(it) = self.item(entry.id) else { return self.notify("Запись недоступна") };
            let new = op.apply(&it.text);
            if new != it.text {
                edits.push((it.id, new, None));
                old.push((it.id, it.text.clone(), it.html.clone()));
            }
        }
        let n = old.len() as i64;
        if n == 0 {
            return self.notify("Нет изменений");
        }
        if let Err(e) = self.store.edit_texts(&edits) {
            return self.notify(&format!("Ошибка: {e}"));
        }
        self.refresh();
        self.toast(
            &format!("Изменено: {n} {}", fmt::plural(n, "запись", "записи", "записей")),
            Some(Undo::Edit(old)),
        );
    }

    fn open_replace(&self) {
        let n = self.checked.borrow().len();
        let scope = if n > 0 {
            format!("Применится к выделенным записям: {n}.")
        } else {
            "Применится ко всем текстовым записям (закреплённым тоже).".into()
        };
        self.fr_status.set_text(&scope);
        self.stack.set_visible_child_name("replace");
        self.fr_find.grab_focus();
    }

    fn apply_replace(self: &Rc<Self>) {
        let find = self.fr_find.text().to_string();
        let with = self.fr_with.text().to_string();
        let replace = match fmt::replacement(&find, &with, self.fr_regex.is_active(), self.fr_case.is_active()) {
            Ok(replace) => replace,
            Err(e) => return self.fr_status.set_text(&format!("Ошибка в выражении: {e}")),
        };
        let ids: Vec<i64> = if !self.checked.borrow().is_empty() {
            self.checked.borrow().iter().copied().collect()
        } else {
            self.items.borrow().iter().map(|i| i.id).collect()
        };
        let mut edits = Vec::new();
        let (mut total, mut old) = (0usize, Vec::new());
        for entry in self.items.borrow().iter().filter(|i| ids.contains(&i.id) && i.kind == Kind::Text) {
            let Some(it) = self.item(entry.id) else { return self.notify("Запись недоступна") };
            let (new, n) = replace(&it.text);
            if new != it.text {
                total += n;
                edits.push((it.id, new, None));
                old.push((it.id, it.text.clone(), it.html.clone()));
            }
        }
        let recs = old.len() as i64;
        if recs > 0 {
            if let Err(e) = self.store.edit_texts(&edits) {
                self.fr_status.set_text(&format!("Ошибка: {e}"));
                return;
            }
            self.refresh();
        }
        self.fr_status.set_text(&format!(
            "Замен: {total} в {recs} {}.",
            fmt::plural(recs, "записи", "записях", "записях")
        ));
        if recs > 0 {
            self.toast(&format!("Заменено: {total}"), Some(Undo::Edit(old)));
        }
    }

    fn save_to_file(self: &Rc<Self>, id: i64) {
        let Some(it) = self.item(id) else { return };
        let name = match it.kind {
            Kind::Image => "clip.png",
            _ => "clip.txt",
        };
        let dialog = gtk4::FileDialog::builder().title("Сохранить запись").initial_name(name).build();
        self.dialog_open.set(true);
        let ui = self.clone();
        dialog.save(Some(&self.win), gio::Cancellable::NONE, move |res| {
            ui.dialog_open.set(false);
            let Ok(file) = res else { return };
            let Some(path) = file.path() else { return ui.notify("Выберите локальный файл") };
            match export_file(&ui.store, &it, &path) {
                Ok(()) => ui.notify(&format!("Сохранено: {}", path.display())),
                Err(e) => ui.notify(&format!("{e:#}")),
            }
        });
    }

    // ---------------- настройки ----------------

    fn apply_style(&self) {
        let cfg = self.cfg.borrow();
        self.css.load_from_string(&style::css(&cfg));
        self.help_btn.set_visible(cfg.show_hints);
    }

    fn apply_wallpaper(&self) {
        let path = self.cfg.borrow().wallpaper.clone();
        if path.is_empty() || !std::path::Path::new(&path).exists() {
            self.wall.set_paintable(gdk::Paintable::NONE);
            self.wall.set_visible(false);
        } else {
            self.wall.set_file(Some(&gio::File::for_path(&path)));
            self.wall.set_visible(true);
        }
    }

    fn report_config(&self, error: Option<ConfigError>) {
        self.config_error.set(error);
        if matches!(error, Some(ConfigError::Read | ConfigError::Invalid)) {
            self.capture_gen.set(self.capture_gen.get() + 1);
            self.copied_files.borrow_mut().clear();
            self.update_file_shortcut();
        }
        self.config_notice.row.set_visible(error.is_some());
        if let Some(err) = error {
            self.config_notice.text.set_text(err.message());
            eprintln!("copyboard: {}", err.message());
        }
    }

    fn retry_config(self: &Rc<Self>) {
        if self.config_error.get() == Some(ConfigError::Write) {
            self.save_config();
            return;
        }
        match Config::load() {
            Err(e) => self.report_config(Some(e)),
            Ok(cfg) => {
                self.report_config(None);
                self.replace_config(cfg);
            }
        }
    }

    fn replace_config(self: &Rc<Self>, cfg: Config) {
        *self.cfg.borrow_mut() = cfg;
        self.apply_wallpaper();
        self.apply_style();
        self.update_file_shortcut();
        self.rebuild_list();
        if let Some(old) = self.stack.child_by_name("settings") {
            let visible = self.stack.visible_child_name().as_deref() == Some("settings");
            self.stack.remove(&old);
            self.stack.add_named(&settings::build(self), Some("settings"));
            if visible {
                self.stack.set_visible_child_name("settings");
            }
        }
    }

    fn save_config(&self) {
        self.save_pending.set(false);
        if matches!(self.config_error.get(), Some(ConfigError::Read | ConfigError::Invalid)) {
            return;
        }
        self.report_config(self.cfg.borrow().save().err());
    }

    fn flush_config(&self) {
        if self.save_pending.get() {
            self.save_config();
        }
    }

    fn save_cfg_later(self: &Rc<Self>) {
        if self.config_error.get().is_some() || self.save_pending.replace(true) {
            return;
        }
        let ui = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(400), move || ui.flush_config());
    }

    /// Миниатюры зависят от размеров — сбросить кэш и перестроить список.
    fn rebuild_list(self: &Rc<Self>) {
        self.textures.borrow_mut().clear();
        self.refresh();
    }
}

fn export_file(store: &Store, item: &Item, path: &std::path::Path) -> Result<()> {
    use anyhow::Context;
    let png;
    let data = if item.kind == Kind::Image {
        png = store.image(item.id).context("Ошибка чтения снимка")?
            .filter(|bytes| !bytes.is_empty()).context("Снимок недоступен")?;
        png.as_slice()
    } else {
        item.text.as_bytes()
    };
    glib::file_set_contents_full(path, data, glib::FileSetContentsFlags::CONSISTENT, 0o600)
        .context("Ошибка записи файла")
}

#[test]
fn export_preserves_destination_on_failure() -> Result<()> {
    use std::fs;
    let store = Store::open_at(":memory:".into())?;
    let mut buf = std::io::Cursor::new(Vec::new());
    image::GrayImage::new(2, 2).write_to(&mut buf, image::ImageFormat::Png)?;
    let png = buf.into_inner();
    let (id, _) = store.add_limited(NewItem::Image {
        png: png.clone(), thumb: png.clone(), width: 2, height: 2,
    }, "", 10, 0)?;
    let item = store.list(false)?.remove(0);
    let dir = std::env::temp_dir().join(format!("export-{}-{}", std::process::id(), store::now()));
    fs::create_dir(&dir)?;
    let path = dir.join("old.png");
    fs::write(&path, b"original")?;
    let batch = store.delete(&[id])?.unwrap();
    assert!(export_file(&store, &item, &path).is_err());
    assert_eq!(fs::read(&path)?, b"original");
    store.undo(batch)?;
    // Имя цели допустимо, но места для суффикса временного файла нет.
    let long = dir.join("a".repeat(255));
    fs::write(&long, b"original")?;
    assert!(export_file(&store, &item, &long).is_err());
    assert_eq!(fs::read(&long)?, b"original");
    let blocked = dir.join("blocked");
    fs::create_dir(&blocked)?;
    assert!(export_file(&store, &item, &blocked).is_err());
    assert_eq!(fs::read_dir(&dir)?.count(), 3);
    export_file(&store, &item, &path)?;
    assert_eq!(fs::read(&path)?, png);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Ocr {
    /// Alt+V — вставить в прежнее окно
    Paste,
    /// Ctrl+Alt+V — в буфер и открыть правку
    Edit,
    /// `copyboard ocr ID` — только в буфер
    Copy,
}

/// Свои значки (тема значков пользователя может их не содержать, а GTK4 не ищет в Adwaita).
/// Пишутся в ~/.cache/copyboard/icons и подключаются как «бестемные».
const ICONS: [(&str, &[u8]); 5] = [
    ("cb-settings-symbolic.svg", include_bytes!("../../icons/cb-settings-symbolic.svg")),
    ("cb-replace-symbolic.svg", include_bytes!("../../icons/cb-replace-symbolic.svg")),
    ("cb-pin-symbolic.svg", include_bytes!("../../icons/cb-pin-symbolic.svg")),
    ("cb-edit-symbolic.svg", include_bytes!("../../icons/cb-edit-symbolic.svg")),
    ("cb-undo-symbolic.svg", include_bytes!("../../icons/cb-undo-symbolic.svg")),
];

fn install_icons(display: &gdk::Display) {
    let dir = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("copyboard").join("icons");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    for (name, data) in ICONS {
        let path = dir.join(name);
        if std::fs::read(&path).ok().as_deref() != Some(data) {
            let _ = std::fs::write(&path, data);
        }
    }
    gtk4::IconTheme::for_display(display).add_search_path(&dir);
}
