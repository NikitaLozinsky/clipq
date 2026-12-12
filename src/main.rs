//! copyboard — история буфера обмена в духе Win+V для bspwm/X11.
//!
//! Один процесс-демон следит за буфером, хранит историю и держит окно скрытым;
//! `copyboard` (без аргументов) показывает или прячет окно, при необходимости запуская демон.

mod clip;
mod config;
mod fmt;
mod ipc;
mod ocr;
mod store;
mod ui;
mod x11;

use clap::{Parser, Subcommand};
use gtk4::prelude::*;
use gtk4::{gio, glib};

#[derive(Parser)]
#[command(name = "copyboard", version, about = "История буфера обмена (Super+V)")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Показать или спрятать окно (по умолчанию)
    Toggle,
    /// Показать окно
    Show,
    /// Открыть настройки
    Settings,
    /// Запустить демон без окна (для автозапуска)
    Daemon {
        /// Команда сразу после запуска (toggle, show, settings)
        #[arg(long)]
        then: Option<String>,
    },
    /// Очистить историю (закреплённые остаются)
    Clear {
        /// Вместе с закреплёнными
        #[arg(long)]
        all: bool,
    },
    /// Напечатать последние записи
    List {
        #[arg(short, default_value_t = 20)]
        n: usize,
    },
    /// Положить запись в буфер (без вставки)
    Copy {
        /// Номер записи из `copyboard list`
        id: i64,
        /// original, plain, md-rich, md-strip, md-raw, code, oneline, upper, lower,
        /// paths, names, image-file, image-path, image-link
        #[arg(short, long, default_value = "original")]
        format: String,
    },
    /// Распознать текст на картинке-записи и положить его в буфер (как Alt+V)
    Ocr {
        /// Номер записи из `copyboard list`
        id: i64,
    },
    /// Спрятать окно
    Hide,
    /// Завершить демон
    Quit,
}

fn exe() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Проект назывался clipq: перенести его настройки и историю, если новых ещё нет.
fn migrate() {
    for base in [dirs::config_dir(), dirs::data_dir()].into_iter().flatten() {
        let (old, new) = (base.join("clipq"), base.join("copyboard"));
        if old.is_dir() && !new.exists() {
            let _ = std::fs::rename(&old, &new);
        }
    }
}

fn main() -> glib::ExitCode {
    // До запуска потоков и GTK. Для небольшого окна не нужен контекст GPU.
    if std::env::var_os("GSK_RENDERER").is_none() && std::env::var_os("GDK_DISABLE").is_none() {
        unsafe { std::env::set_var("GDK_DISABLE", "gl,vulkan") };
    }
    migrate();
    let cli = Cli::parse();
    match cli.cmd.unwrap_or(Cmd::Toggle) {
        Cmd::List { n } => {
            let store = match store::Store::open() {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("copyboard: {e}");
                    return glib::ExitCode::FAILURE;
                }
            };
            for it in store.list(true).unwrap_or_default().into_iter().take(n) {
                let pin = if it.pinned { "★" } else { " " };
                let body = match it.kind {
                    store::Kind::Image => format!("[картинка {}×{}]", it.width, it.height),
                    _ => fmt::one_line(&it.text).chars().take(100).collect(),
                };
                println!("{pin} {:>5}  {body}", it.id);
            }
            glib::ExitCode::SUCCESS
        }
        Cmd::Clear { all } => {
            let cmd = if all { "clear-all" } else { "clear" };
            if ipc::send(cmd).is_err()
                && let Ok(store) = store::Store::open()
            {
                let _ = store.clear(all);
                let _ = store.purge_deleted();
            }
            glib::ExitCode::SUCCESS
        }
        Cmd::Quit => {
            let _ = ipc::send("quit");
            glib::ExitCode::SUCCESS
        }
        Cmd::Ocr { id } => {
            if ipc::send(&format!("ocr {id}")).is_err() {
                eprintln!("copyboard: демон не запущен");
                return glib::ExitCode::FAILURE;
            }
            glib::ExitCode::SUCCESS
        }
        Cmd::Hide => {
            let _ = ipc::send("hide");
            glib::ExitCode::SUCCESS
        }
        Cmd::Copy { id, format } => {
            if fmt::PasteFmt::from_id(&format).is_none() {
                eprintln!("copyboard: неизвестный формат {format}");
                return glib::ExitCode::FAILURE;
            }
            if ipc::send(&format!("copy {id} {format}")).is_err() {
                eprintln!("copyboard: демон не запущен");
                return glib::ExitCode::FAILURE;
            }
            glib::ExitCode::SUCCESS
        }
        Cmd::Daemon { then } => {
            if ipc::send("ping").is_ok() {
                eprintln!("copyboard: демон уже запущен");
                return glib::ExitCode::SUCCESS;
            }
            run_daemon(then)
        }
        cmd => {
            let name = match cmd {
                Cmd::Show => "show",
                Cmd::Settings => "settings",
                _ => "toggle",
            };
            // путь к себе — демон перезапустится, если его пересобрали
            if ipc::send(&format!("{name} {}", exe())).is_ok() {
                return glib::ExitCode::SUCCESS;
            }
            let first = if name == "toggle" { "show" } else { name };
            run_daemon(Some(first.to_string()))
        }
    }
}

fn run_daemon(then: Option<String>) -> glib::ExitCode {
    let rx = match ipc::listen() {
        Ok(rx) => rx,
        Err(e) => {
            // демон успел запуститься параллельно
            if let Some(t) = &then
                && ipc::send(t).is_ok()
            {
                return glib::ExitCode::SUCCESS;
            }
            eprintln!("copyboard: сокет {}: {e}", ipc::socket_path().display());
            return glib::ExitCode::FAILURE;
        }
    };
    glib::set_prgname(Some("copyboard"));
    glib::set_application_name("copyboard");

    let app = gtk4::Application::builder()
        .application_id("local.milk13.copyboard")
        // без D-Bus: единственность держит сокет
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let rx = std::cell::RefCell::new(Some(rx));
    let then = std::cell::RefCell::new(then);
    app.connect_activate(move |app| {
        let Some(rx) = rx.borrow_mut().take() else { return };
        // демон живёт и без окон
        std::mem::forget(app.hold());
        let ui = match ui::Ui::new(app) {
            Ok(ui) => ui,
            Err(e) => {
                eprintln!("copyboard: {e}");
                app.quit();
                return;
            }
        };
        if let Some(cmd) = then.borrow_mut().take() {
            ui.command(&cmd);
        }
        glib::spawn_future_local(async move {
            while let Ok(cmd) = rx.recv().await {
                ui.command(&cmd);
            }
        });
    });
    let code = app.run_with_args::<&str>(&[]);
    let _ = std::fs::remove_file(ipc::socket_path());
    code
}
