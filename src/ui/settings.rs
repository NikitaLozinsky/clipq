//! Страница «Настройки»: всё применяется сразу и сохраняется в ~/.config/copyboard/config.json.

use super::Ui;
use crate::config::{ColumnLayout, Config, IconPos, KindStyle, Position};
use gtk4::prelude::*;
use gtk4::{gdk, gio, pango};
use std::rc::Rc;

/// Что перестроить после правки.
#[derive(Clone, Copy)]
enum Apply {
    Style,
    Wallpaper,
    List,
    Shortcuts,
    Nothing,
}

fn changed(ui: &Rc<Ui>, what: Apply) {
    match what {
        Apply::Style => ui.apply_style(),
        Apply::Wallpaper => {
            ui.apply_style();
            ui.apply_wallpaper();
        }
        Apply::List => {
            ui.apply_style();
            ui.rebuild_list();
        }
        Apply::Shortcuts => ui.update_file_shortcut(),
        Apply::Nothing => {}
    }
    ui.save_cfg_later();
}

fn row(title: &str, hint: Option<&str>, widget: &impl IsA<gtk4::Widget>) -> gtk4::Box {
    let b = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    b.add_css_class("settings-row");
    let text = gtk4::Box::new(gtk4::Orientation::Vertical, 1);
    text.set_hexpand(true);
    text.set_valign(gtk4::Align::Center);
    let l = gtk4::Label::new(Some(title));
    l.set_xalign(0.0);
    l.set_wrap(true);
    text.append(&l);
    // пояснение — во всплывающей подсказке при наведении
    if let Some(h) = hint {
        b.set_tooltip_text(Some(h));
        let i = gtk4::Label::new(Some("ⓘ"));
        i.add_css_class("info");
        let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        text.remove(&l);
        line.append(&l);
        line.append(&i);
        text.append(&line);
    }
    b.append(&text);
    widget.set_valign(gtk4::Align::Center);
    b.append(widget);
    b
}

fn section(title: &str) -> gtk4::Label {
    let l = gtk4::Label::new(Some(title));
    l.set_xalign(0.0);
    l.add_css_class("section");
    l
}

fn scale(
    ui: &Rc<Ui>,
    min: f64,
    max: f64,
    step: f64,
    digits: i32,
    get: fn(&Config) -> f64,
    set: fn(&mut Config, f64),
    what: Apply,
) -> gtk4::Scale {
    let s = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, min, max, step);
    s.set_value(get(&ui.cfg.borrow()));
    s.set_digits(digits);
    s.set_draw_value(true);
    s.set_value_pos(gtk4::PositionType::Left);
    s.set_size_request(220, -1);
    let ui = ui.clone();
    s.connect_value_changed(move |s| {
        set(&mut ui.cfg.borrow_mut(), s.value());
        changed(&ui, what);
    });
    s
}

fn spin(
    ui: &Rc<Ui>,
    min: f64,
    max: f64,
    step: f64,
    get: fn(&Config) -> f64,
    set: fn(&mut Config, f64),
    what: Apply,
) -> gtk4::SpinButton {
    let s = gtk4::SpinButton::with_range(min, max, step);
    s.set_value(get(&ui.cfg.borrow()));
    let ui = ui.clone();
    s.connect_value_changed(move |s| {
        set(&mut ui.cfg.borrow_mut(), s.value());
        changed(&ui, what);
    });
    s
}

fn switch(ui: &Rc<Ui>, get: fn(&Config) -> bool, set: fn(&mut Config, bool), what: Apply) -> gtk4::Switch {
    let s = gtk4::Switch::new();
    s.set_active(get(&ui.cfg.borrow()));
    let ui = ui.clone();
    s.connect_active_notify(move |s| {
        set(&mut ui.cfg.borrow_mut(), s.is_active());
        changed(&ui, what);
    });
    s
}

fn color(ui: &Rc<Ui>, get: fn(&Config) -> String, set: fn(&mut Config, String)) -> gtk4::ColorDialogButton {
    let dialog = gtk4::ColorDialog::new();
    dialog.set_with_alpha(false);
    let b = gtk4::ColorDialogButton::new(Some(dialog));
    if let Ok(c) = gdk::RGBA::parse(get(&ui.cfg.borrow())) {
        b.set_rgba(&c);
    }
    let ui = ui.clone();
    b.connect_rgba_notify(move |b| {
        let c = b.rgba();
        let hex = format!(
            "#{:02x}{:02x}{:02x}",
            (c.red() * 255.0).round() as u8,
            (c.green() * 255.0).round() as u8,
            (c.blue() * 255.0).round() as u8
        );
        set(&mut ui.cfg.borrow_mut(), hex);
        changed(&ui, Apply::Style);
    });
    b
}

fn entry(ui: &Rc<Ui>, get: fn(&Config) -> String, set: fn(&mut Config, String), what: Apply) -> gtk4::Entry {
    let e = gtk4::Entry::new();
    e.set_text(&get(&ui.cfg.borrow()));
    e.set_width_chars(22);
    let ui = ui.clone();
    e.connect_changed(move |e| {
        set(&mut ui.cfg.borrow_mut(), e.text().to_string());
        changed(&ui, what);
    });
    e
}

/// Выпадающий список из вариантов перечисления.
fn choice<T: Copy + PartialEq + 'static>(
    ui: &Rc<Ui>,
    all: &'static [T],
    label: fn(T) -> &'static str,
    get: fn(&Config) -> T,
    set: fn(&mut Config, T),
    what: Apply,
) -> gtk4::DropDown {
    let names: Vec<&str> = all.iter().map(|v| label(*v)).collect();
    let d = gtk4::DropDown::from_strings(&names);
    d.set_selected(all.iter().position(|v| *v == get(&ui.cfg.borrow())).unwrap_or(0) as u32);
    let ui = ui.clone();
    d.connect_selected_notify(move |d| {
        set(&mut ui.cfg.borrow_mut(), all[d.selected() as usize % all.len()]);
        changed(&ui, what);
    });
    d
}

fn list_from(s: &str) -> Vec<String> {
    s.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect()
}

fn history_limits(ui: &Rc<Ui>, body: &gtk4::Box) {
    use crate::fmt::human_size;
    use std::cell::RefCell;
    body.append(&section("История на диске"));
    let usage = gtk4::Label::new(None);
    usage.set_xalign(0.0);
    usage.set_wrap(true);
    body.append(&usage);
    let count = gtk4::SpinButton::with_range(10.0, 10000.0, 10.0);
    let size = gtk4::SpinButton::with_range(0.0, 1048576.0, 1.0);
    body.append(&row("Число записей", Some("Без закреплённых записей"), &count));
    body.append(&row("Лимит, МиБ (0 — выключен)", Some("Включая закреплённые, без внешних файлов. SQLite использует свободные страницы повторно. Файл базы может не уменьшиться."), &size));
    let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let apply = gtk4::Button::with_label("Применить");
    let cancel = gtk4::Button::with_label("Отмена");
    buttons.append(&apply);
    buttons.append(&cancel);
    body.append(&buttons);

    let draft = Rc::new(RefCell::new(None));
    let update = {
        let ui = Rc::downgrade(ui);
        let count = count.downgrade();
        let size = size.downgrade();
        let apply = apply.downgrade();
        let draft = draft.clone();
        move || {
            let (Some(ui), Some(count), Some(size), Some(apply)) =
                (ui.upgrade(), count.upgrade(), size.upgrade(), apply.upgrade()) else {return};
            let n = count.value_as_int() as usize;
            let mib = size.value_as_int() as u32;
            let bytes = i64::from(mib) << 20;
            draft.borrow_mut().take();
            apply.set_sensitive(false);
            let Ok(plan) = ui.store.forecast(n, bytes, None) else {
                usage.set_text("Не удалось рассчитать размер истории");
                return;
            };
            let disk = |path| match std::fs::metadata(path) {
                Ok(m) => human_size(m.len() as i64),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => "0 Б".into(),
                Err(_) => "нет данных".into(),
            };
            let path = crate::store::Store::path();
            let mut wal = path.as_os_str().to_owned();
            wal.push("-wal");
            let share = 100.0 * plan.pinned as f64 / plan.total.max(1) as f64;
            let mut text = format!("Данные {} · закреплено {} ({share:.0}%)\nБаза {} · WAL {}",
                human_size(plan.total), human_size(plan.pinned), disk(path), disk(wal.into()));
            if bytes > 0 && plan.pinned >= bytes {
                text.push_str("\nЗакреплённые занимают весь лимит. Новые записи не поместятся.");
            }
            let remove = plan.victims.len();
            if remove > 0 {
                text.push_str(&format!("\nБудет удалено без отмены: {remove} · {}", human_size(plan.freed)));
            }
            usage.set_text(&text);
            apply.set_label(if remove > 0 { "Применить и удалить" } else { "Применить" });
            let cfg = ui.cfg.borrow();
            apply.set_sensitive(remove > 0 || cfg.max_items != n || cfg.history_mib != mib);
            *draft.borrow_mut() = Some((n, mib, plan));
        }
    };
    for spin in [&count, &size] {
        let update = update.clone();
        spin.connect_value_changed(move |_| update());
    }
    let reset = {
        let ui = Rc::downgrade(ui);
        let update = update.clone();
        move || {
            let Some(ui) = ui.upgrade() else { return };
            let cfg = ui.cfg.borrow();
            count.set_value(cfg.max_items as f64);
            size.set_value(cfg.history_mib as f64);
            update();
        }
    };
    let on_map = reset.clone();
    buttons.connect_map(move |_| on_map());
    cancel.connect_clicked(move |_| reset());
    let ui = Rc::downgrade(ui);
    apply.connect_clicked(move |_| {
        let Some(ui) = ui.upgrade() else {return};
        let Some((n, mib, plan)) = draft.take() else {return};
        let mut cfg = ui.cfg.borrow().clone();
        cfg.max_items = n;
        cfg.history_mib = mib;
        let mut saved = false;
        let result = ui.store.apply_limits(n, i64::from(mib) << 20, &plan, || {
            anyhow::ensure!(ui.config_error.get().is_none(), "Сначала восстановите настройки");
            cfg.save().map_err(|_| anyhow::anyhow!("Не удалось сохранить настройки"))?;
            saved = true;
            Ok(())
        });
        match result {
            Ok(()) => {
                *ui.cfg.borrow_mut() = cfg;
                ui.refresh();
                ui.notify("Лимиты истории сохранены");
            }
            Err(e) => {
                if saved { ui.save_config(); }
                ui.notify(&e.to_string());
            }
        }
        update();
    });
}

pub fn build(ui: &Rc<Ui>) -> gtk4::Widget {
    let page = gtk4::Box::new(gtk4::Orientation::Vertical, 8);

    let head = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    let back = gtk4::Button::from_icon_name("go-previous-symbolic");
    back.set_tooltip_text(Some("Назад (Esc)"));
    let u = ui.clone();
    back.connect_clicked(move |_| u.stack.set_visible_child_name("list"));
    head.append(&back);
    let title = gtk4::Label::new(Some("Настройки"));
    title.add_css_class("title");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    head.append(&title);
    let reset = gtk4::Button::with_label("Сбросить");
    reset.set_tooltip_text(Some("Вернуть все настройки по умолчанию"));
    head.append(&reset);
    page.append(&head);

    let body = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    body.set_margin_end(10);
    let scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .child(&body)
        .build();
    page.append(&scroll);

    // --- обои ---
    body.append(&section("Обои и прозрачность"));
    let wall_name = gtk4::Label::new(None);
    wall_name.set_ellipsize(pango::EllipsizeMode::Middle);
    wall_name.set_max_width_chars(18);
    wall_name.add_css_class("meta");
    let show_name = {
        let wall_name = wall_name.clone();
        move |p: &str| {
            let name = std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "нет".into());
            wall_name.set_text(&name);
            wall_name.set_tooltip_text(Some(p));
        }
    };
    show_name(&ui.cfg.borrow().wallpaper);
    let pick = gtk4::Button::with_label("Выбрать…");
    let clear = gtk4::Button::from_icon_name("window-close-symbolic");
    clear.set_tooltip_text(Some("Убрать обои"));
    let wall_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    wall_box.append(&wall_name);
    wall_box.append(&pick);
    wall_box.append(&clear);
    {
        let ui = ui.clone();
        let show_name = show_name.clone();
        pick.connect_clicked(move |_| {
            let filter = gtk4::FileFilter::new();
            filter.set_name(Some("Картинки"));
            filter.add_mime_type("image/*");
            let filters = gio::ListStore::new::<gtk4::FileFilter>();
            filters.append(&filter);
            let dialog = gtk4::FileDialog::builder()
                .title("Обои для окна")
                .filters(&filters)
                .default_filter(&filter)
                .build();
            ui.dialog_open.set(true);
            let ui2 = ui.clone();
            let show_name = show_name.clone();
            dialog.open(Some(&ui.win), gio::Cancellable::NONE, move |res| {
                ui2.dialog_open.set(false);
                if let Ok(f) = res
                    && let Some(p) = f.path()
                {
                    let p = p.to_string_lossy().into_owned();
                    show_name(&p);
                    ui2.cfg.borrow_mut().wallpaper = p;
                    changed(&ui2, Apply::Wallpaper);
                }
            });
        });
    }
    {
        let ui = ui.clone();
        clear.connect_clicked(move |_| {
            ui.cfg.borrow_mut().wallpaper.clear();
            show_name("");
            changed(&ui, Apply::Wallpaper);
        });
    }
    body.append(&row("Обои окна", Some("Картинка под списком; размытие и затемнение — ниже"), &wall_box));
    body.append(&row(
        "Размытие обоев",
        None,
        &scale(ui, 0.0, 40.0, 1.0, 0, |c| c.wallpaper_blur, |c, v| c.wallpaper_blur = v, Apply::Style),
    ));
    body.append(&row(
        "Затемнение",
        Some("Поверх обоев, чтобы текст читался"),
        &scale(ui, 0.0, 0.95, 0.05, 2, |c| c.dim, |c, v| c.dim = v, Apply::Style),
    ));
    body.append(&row(
        "Непрозрачность окна",
        Some("Меньше — сквозь окно виден рабочий стол (размытие даёт picom)"),
        &scale(ui, 0.0, 1.0, 0.02, 2, |c| c.opacity, |c, v| c.opacity = v, Apply::Style),
    ));
    body.append(&row(
        "Непрозрачность карточек",
        None,
        &scale(ui, 0.0, 1.0, 0.02, 2, |c| c.card_opacity, |c, v| c.card_opacity = v, Apply::Style),
    ));

    // --- текст и цвета ---
    body.append(&section("Текст и цвета"));
    let font_btn = gtk4::FontDialogButton::new(Some(gtk4::FontDialog::new()));
    font_btn.set_level(gtk4::FontLevel::Family);
    font_btn.set_use_font(true);
    {
        let fam = ui.cfg.borrow().font_family.clone();
        let fam = if fam.is_empty() { "Sans".to_string() } else { fam };
        font_btn.set_font_desc(&pango::FontDescription::from_string(&fam));
        let ui = ui.clone();
        font_btn.connect_font_desc_notify(move |b| {
            if let Some(fd) = b.font_desc()
                && let Some(f) = fd.family()
            {
                ui.cfg.borrow_mut().font_family = f.to_string();
                changed(&ui, Apply::Style);
            }
        });
    }
    let font_reset = gtk4::Button::from_icon_name("cb-undo-symbolic");
    font_reset.set_tooltip_text(Some("Системный шрифт"));
    {
        let ui = ui.clone();
        let font_btn = font_btn.clone();
        font_reset.connect_clicked(move |_| {
            font_btn.set_font_desc(&pango::FontDescription::from_string("Sans"));
            ui.cfg.borrow_mut().font_family.clear();
            changed(&ui, Apply::Style);
        });
    }
    let font_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    font_box.append(&font_btn);
    font_box.append(&font_reset);
    body.append(&row("Шрифт", None, &font_box));
    body.append(&row(
        "Размер текста, pt",
        None,
        &spin(ui, 6.0, 30.0, 0.5, |c| c.font_size, |c, v| c.font_size = v, Apply::Style),
    ));
    body.append(&row(
        "Моноширинный текст записей",
        Some("Удобно для кода"),
        &switch(ui, |c| c.mono_items, |c, v| c.mono_items = v, Apply::List),
    ));
    body.append(&row("Акцент", None, &color(ui, |c| c.accent.clone(), |c, v| c.accent = v)));
    body.append(&row("Цвет текста", None, &color(ui, |c| c.text_color.clone(), |c, v| c.text_color = v)));
    body.append(&row("Фон окна", None, &color(ui, |c| c.bg_color.clone(), |c, v| c.bg_color = v)));
    body.append(&row("Фон карточек", None, &color(ui, |c| c.card_color.clone(), |c, v| c.card_color = v)));
    body.append(&row(
        "Скругление углов",
        None,
        &scale(ui, 0.0, 30.0, 1.0, 0, |c| c.radius, |c, v| c.radius = v, Apply::Style),
    ));

    // --- окно и список ---
    body.append(&section("Окно и список"));
    body.append(&row(
        "Ширина окна",
        Some("Применяется при следующем открытии"),
        &spin(ui, 320.0, 2400.0, 10.0, |c| c.width as f64, |c, v| c.width = v as i32, Apply::Nothing),
    ));
    body.append(&row(
        "Высота окна",
        None,
        &spin(ui, 300.0, 1700.0, 10.0, |c| c.height as f64, |c, v| c.height = v as i32, Apply::Nothing),
    ));
    let pos_names: Vec<&str> = Position::ALL.iter().map(|p| p.label()).collect();
    let pos = gtk4::DropDown::from_strings(&pos_names);
    pos.set_selected(Position::ALL.iter().position(|p| *p == ui.cfg.borrow().position).unwrap_or(0) as u32);
    {
        let ui = ui.clone();
        pos.connect_selected_notify(move |d| {
            ui.cfg.borrow_mut().position = Position::ALL[d.selected() as usize % Position::ALL.len()];
            changed(&ui, Apply::Nothing);
        });
    }
    body.append(&row(
        "Где открывать",
        Some("Окно можно перетаскивать мышью за шапку; «Где оставили» — открывать там, куда его перетащили"),
        &pos,
    ));
    body.append(&row(
        "Строк текста в карточке",
        None,
        &spin(ui, 1.0, 30.0, 1.0, |c| c.preview_lines as f64, |c, v| c.preview_lines = v as i32, Apply::List),
    ));
    body.append(&row(
        "Высота миниатюр, px",
        None,
        &spin(ui, 40.0, 600.0, 10.0, |c| c.thumb_height as f64, |c, v| c.thumb_height = v as i32, Apply::List),
    ));
    body.append(&row(
        "Подписи под записями",
        Some("Когда, откуда, размер"),
        &switch(ui, |c| c.show_meta, |c, v| c.show_meta = v, Apply::List),
    ));
    body.append(&row(
        "Анимации",
        Some("Удалённые записи уезжают вправо и схлопываются"),
        &switch(ui, |c| c.animations, |c, v| c.animations = v, Apply::Nothing),
    ));
    body.append(&row(
        "Кнопка «?» со списком клавиш",
        Some("Открывается при наведении на «?» в шапке"),
        &switch(ui, |c| c.show_hints, |c, v| c.show_hints = v, Apply::Style),
    ));
    body.append(&row(
        "Закреплённые сверху",
        None,
        &switch(ui, |c| c.pinned_on_top, |c, v| c.pinned_on_top = v, Apply::List),
    ));

    // --- карточки: тип записи ---
    body.append(&section("Карточки: тип записи"));
    body.append(&row(
        "Вид",
        Some("Как отличать текст, картинки и файлы"),
        &choice(ui, &KindStyle::ALL, KindStyle::label, |c| c.kind_style, |c, v| c.kind_style = v, Apply::List),
    ));
    body.append(&row(
        "Где значок",
        Some("Для видов со значком. «В подписи» — только когда подписи включены"),
        &choice(ui, &IconPos::ALL, IconPos::label, |c| c.kind_icon_pos, |c, v| c.kind_icon_pos = v, Apply::List),
    ));
    body.append(&row(
        "Размер значка, px",
        Some("И значка, и плитки"),
        &spin(ui, 8.0, 48.0, 1.0, |c| c.kind_icon_size as f64, |c, v| c.kind_icon_size = v as i32, Apply::Style),
    ));
    body.append(&row(
        "Ширина полоски, px",
        None,
        &spin(ui, 1.0, 12.0, 1.0, |c| c.stripe_width as f64, |c, v| c.stripe_width = v as i32, Apply::Style),
    ));
    body.append(&row(
        "Цвет: текст",
        None,
        &color(ui, |c| c.kind_text_color.clone(), |c, v| c.kind_text_color = v),
    ));
    body.append(&row(
        "Цвет: картинки",
        None,
        &color(ui, |c| c.kind_image_color.clone(), |c, v| c.kind_image_color = v),
    ));
    body.append(&row(
        "Цвет: файлы",
        None,
        &color(ui, |c| c.kind_files_color.clone(), |c, v| c.kind_files_color = v),
    ));

    // --- карточки: кнопки ---
    body.append(&section("Карточки: кнопки"));
    body.append(&row(
        "«Ссылка» вместо «Текст» под картинкой",
        Some("По умолчанию кнопка распознаёт и вставляет текст. Alt+V и Alt+Enter доступны в обоих режимах."),
        &switch(ui, |c| c.image_link_button, |c, v| c.image_link_button = v, Apply::List),
    ));
    // какие кнопки вынести в колонку — переключатели со значками; остальное — в меню «⋮»
    let btns = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    let toggles: [(&str, &str, fn(&Config) -> bool, fn(&mut Config, bool)); 5] = [
        ("cb-pin-symbolic", "Закрепить", |c| c.col_pin, |c, v| c.col_pin = v),
        ("cb-edit-symbolic", "Изменить", |c| c.col_edit, |c, v| c.col_edit = v),
        ("edit-paste-symbolic", "Вставить как…", |c| c.col_paste, |c, v| c.col_paste = v),
        ("window-close-symbolic", "Удалить", |c| c.col_delete, |c, v| c.col_delete = v),
        ("view-more-symbolic", "«⋮» — всё меню записи", |c| c.col_menu, |c, v| c.col_menu = v),
    ];
    for (icon, tip, get, set) in toggles {
        let t = gtk4::ToggleButton::new();
        t.set_icon_name(icon);
        t.set_tooltip_text(Some(tip));
        t.set_active(get(&ui.cfg.borrow()));
        let ui = ui.clone();
        t.connect_toggled(move |t| {
            set(&mut ui.cfg.borrow_mut(), t.is_active());
            changed(&ui, Apply::List);
        });
        btns.append(&t);
    }
    let btn_row = row(
        "Кнопки в колонке справа",
        Some("Включённые видны на каждой карточке. «⋮» открывает всё меню записи (как правая кнопка): вставить как…, скопировать, изменить, закрепить, сохранить, удалить"),
        &btns,
    );
    // пять кнопок не влезают рядом с подписью — подпись сверху, кнопки под ней
    btn_row.set_orientation(gtk4::Orientation::Vertical);
    btn_row.set_spacing(6);
    btns.set_halign(gtk4::Align::Start);
    body.append(&btn_row);
    body.append(&row(
        "Расположение кнопок",
        None,
        &choice(ui, &ColumnLayout::ALL, ColumnLayout::label, |c| c.column_layout, |c, v| c.column_layout = v, Apply::List),
    ));
    body.append(&row(
        "Кнопки — только при наведении",
        Some("Место под колонку остаётся, а кнопки видны при наведении и у выбранной записи"),
        &switch(ui, |c| c.column_on_hover, |c, v| c.column_on_hover = v, Apply::List),
    ));
    body.append(&row(
        "Размер значков кнопок, px",
        None,
        &spin(ui, 10.0, 40.0, 1.0, |c| c.button_icon_size as f64, |c, v| c.button_icon_size = v as i32, Apply::Style),
    ));

    // --- поведение ---
    body.append(&section("Поведение"));
    body.append(&row(
        "Вставлять сразу",
        Some("При выключении только копировать и не перехватывать Ctrl+V для файлов"),
        &switch(ui, |c| c.auto_paste, |c, v| c.auto_paste = v, Apply::Shortcuts),
    ));
    body.append(&row(
        "Прятать при клике мимо окна",
        None,
        &switch(ui, |c| c.hide_on_click_outside, |c, v| c.hide_on_click_outside = v, Apply::Nothing),
    ));
    body.append(&row(
        "Прятать при потере фокуса",
        Some("В bspwm фокус уходит вслед за мышью: если включить, окно пропадёт, как только курсор уйдёт с него"),
        &switch(ui, |c| c.hide_on_focus_out, |c, v| c.hide_on_focus_out = v, Apply::Nothing),
    ));
    body.append(&row(
        "Поднимать вставленное наверх",
        None,
        &switch(ui, |c| c.move_used_to_top, |c, v| c.move_used_to_top = v, Apply::Nothing),
    ));
    history_limits(ui, &body);
    body.append(&row(
        "Запоминать картинки",
        None,
        &switch(ui, |c| c.store_images, |c, v| c.store_images = v, Apply::Nothing),
    ));
    body.append(&row(
        "Картинки не больше, МБ",
        None,
        &spin(ui, 1.0, 500.0, 1.0, |c| c.max_image_mb, |c, v| c.max_image_mb = v, Apply::Nothing),
    ));
    body.append(&row(
        "Разделитель при объединении",
        Some("\\n — новая строка, \\t — табуляция"),
        &entry(ui, |c| c.join_separator.clone(), |c, v| c.join_separator = v, Apply::Nothing),
    ));
    body.append(&row(
        "Языки распознавания текста",
        Some("Для Alt+V на картинке, коды Tesseract через «+»: rus+eng, deu, ukr…"),
        &entry(ui, |c| c.ocr_langs.clone(), |c, v| c.ocr_langs = v, Apply::Nothing),
    ));
    body.append(&row(
        "Файлы в терминал через Ctrl+V",
        Some("Вставлять пути из проводника. Отключите, если Ctrl+V нужен редактору в терминале."),
        &switch(ui, |c| c.terminal_file_ctrl_v, |c, v| c.terminal_file_ctrl_v = v, Apply::Shortcuts),
    ));
    body.append(&row(
        "Картинки в терминал через Ctrl+V",
        Some("Включено — прикреплять PNG в Codex CLI и Antigravity. Выключено — вставлять путь к исходному PNG или к снимку в ~/Screenshots"),
        &switch(ui, |c| c.terminal_image_ctrl_v, |c, v| c.terminal_image_ctrl_v = v, Apply::Nothing),
    ));
    body.append(&row(
        "Файлы в терминал — путями в кавычках",
        Some("Через пробел, пути с пробелами и спецсимволами — в кавычках, как при перетаскивании файла в терминал"),
        &switch(ui, |c| c.terminal_quote_paths, |c, v| c.terminal_quote_paths = v, Apply::Nothing),
    ));
    body.append(&row(
        "Терминалы",
        Some("Классы окон через запятую: вставка через Ctrl+Shift+V"),
        &entry(ui, |c| c.terminal_classes.join(", "), |c, v| c.terminal_classes = list_from(&v), Apply::Shortcuts),
    ));
    body.append(&row(
        "Не запоминать из программ",
        Some("Классы окон через запятую (менеджеры паролей и т.п.)"),
        &entry(ui, |c| c.ignore_classes.join(", "), |c, v| c.ignore_classes = list_from(&v), Apply::Shortcuts),
    ));
    let paths = gtk4::Label::new(Some(&format!(
        "Настройки: {}\nИстория: {}",
        Config::path().display(),
        crate::store::Store::path().display()
    )));
    paths.set_xalign(0.0);
    paths.set_wrap(true);
    paths.set_selectable(true);
    paths.add_css_class("meta");
    paths.set_margin_top(12);
    body.append(&paths);

    {
        let ui = ui.clone();
        reset.connect_clicked(move |_| {
            ui.replace_config(Config::default());
            ui.save_config();
        });
    }
    page.upcast()
}
