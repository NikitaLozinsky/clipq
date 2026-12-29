//! Настройки: ~/.config/copyboard/config.json. Меняются из окна «Настройки» и применяются сразу.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    /// По центру монитора с курсором.
    #[default]
    Center,
    /// Рядом с курсором мыши.
    Cursor,
    /// Сверху по центру.
    Top,
    /// Там, куда окно перетащили в последний раз (за шапку).
    Last,
}

impl Position {
    pub const ALL: [Position; 4] = [Position::Center, Position::Cursor, Position::Top, Position::Last];
    pub fn label(self) -> &'static str {
        match self {
            Position::Center => "По центру экрана",
            Position::Cursor => "У курсора мыши",
            Position::Top => "Сверху по центру",
            Position::Last => "Где оставили",
        }
    }
}

/// Как показывать тип записи (текст, картинка, файлы).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum KindStyle {
    /// Цветная полоска слева и маленький значок в подписи.
    #[default]
    StripeIcon,
    Stripe,
    Icon,
    /// Плитка со значком слева (крупно, занимает колонку).
    Tile,
    None,
}

impl KindStyle {
    pub const ALL: [KindStyle; 5] =
        [KindStyle::StripeIcon, KindStyle::Stripe, KindStyle::Icon, KindStyle::Tile, KindStyle::None];
    pub fn label(self) -> &'static str {
        match self {
            KindStyle::StripeIcon => "Полоска и значок",
            KindStyle::Stripe => "Только полоска",
            KindStyle::Icon => "Только значок в подписи",
            KindStyle::Tile => "Плитка слева",
            KindStyle::None => "Не показывать",
        }
    }
    pub fn stripe(self) -> bool {
        matches!(self, KindStyle::StripeIcon | KindStyle::Stripe)
    }
    pub fn icon(self) -> bool {
        matches!(self, KindStyle::StripeIcon | KindStyle::Icon)
    }
}

/// Где значок типа записи.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum IconPos {
    /// Слева от первой строки.
    #[default]
    Top,
    /// В строке подписи.
    Meta,
}

impl IconPos {
    pub const ALL: [IconPos; 2] = [IconPos::Top, IconPos::Meta];
    pub fn label(self) -> &'static str {
        match self {
            IconPos::Top => "Сверху, у первой строки",
            IconPos::Meta => "Внизу, в подписи",
        }
    }
}

/// Место кнопки в прежних настройках (place_*): нужно только для переноса.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    Column,
    Hover,
    Hidden,
}

/// Колонка кнопок справа: столбиком или в строку.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ColumnLayout {
    #[default]
    Vertical,
    Horizontal,
}

impl ColumnLayout {
    pub const ALL: [ColumnLayout; 2] = [ColumnLayout::Vertical, ColumnLayout::Horizontal];
    pub fn label(self) -> &'static str {
        match self {
            ColumnLayout::Vertical => "Столбиком",
            ColumnLayout::Horizontal => "В строку",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    // --- Вид ---
    /// Картинка-подложка окна (пусто — без обоев).
    pub wallpaper: String,
    /// Размытие обоев, px.
    pub wallpaper_blur: f64,
    /// Затемнение поверх обоев, 0..1.
    pub dim: f64,
    /// Непрозрачность фона окна, 0..1 (меньше — сквозь окно виден рабочий стол).
    pub opacity: f64,
    /// Непрозрачность карточек, 0..1.
    pub card_opacity: f64,
    /// Семейство шрифта (пусто — системный).
    pub font_family: String,
    /// Размер текста, pt.
    pub font_size: f64,
    /// Текст записей моноширинным шрифтом.
    pub mono_items: bool,
    pub accent: String,
    pub text_color: String,
    pub bg_color: String,
    pub card_color: String,
    /// Скругление углов окна и карточек, px.
    pub radius: f64,
    pub width: i32,
    pub height: i32,
    pub position: Position,
    /// Сколько строк текста показывать в карточке.
    pub preview_lines: i32,
    /// Высота миниатюр картинок, px.
    pub thumb_height: i32,
    /// Строка «когда · откуда · размер» под записью.
    pub show_meta: bool,
    /// Показывать под снимком «Ссылка» вместо «Текст».
    pub image_link_button: bool,
    /// Анимации (удаление записей уезжает вправо).
    pub animations: bool,
    /// Как показывать тип записи.
    pub kind_style: KindStyle,
    /// Цвета типов: текст, картинки, файлы.
    pub kind_text_color: String,
    pub kind_image_color: String,
    pub kind_files_color: String,
    /// Где значок типа: сверху у первой строки или в подписи.
    pub kind_icon_pos: IconPos,
    /// Размер значка типа (и плитки), px.
    pub kind_icon_size: i32,
    /// Ширина цветной полоски, px.
    pub stripe_width: i32,
    /// Кнопки в колонке справа (всё остальное — в меню «⋮» и по правой кнопке).
    pub col_pin: bool,
    pub col_edit: bool,
    pub col_paste: bool,
    pub col_delete: bool,
    /// Кнопка «⋮» — меню записи.
    pub col_menu: bool,
    /// Кнопки в колонке: столбиком или в строку.
    pub column_layout: ColumnLayout,
    /// Колонку показывать только при наведении (иначе — всегда).
    pub column_on_hover: bool,
    /// Размер значков на кнопках записи, px.
    pub button_icon_size: i32,
    /// Где окно оставили (левый верхний угол, px X11) — для «Где открывать: где оставили».
    pub last_pos: Option<(i32, i32)>,
    /// Прежние места кнопок: только для переноса в col_*.
    #[serde(skip_serializing)]
    pub place_pin: Option<Place>,
    #[serde(skip_serializing)]
    pub place_edit: Option<Place>,
    #[serde(skip_serializing)]
    pub place_paste: Option<Place>,
    #[serde(skip_serializing)]
    pub place_delete: Option<Place>,
    /// Подсказки по клавишам внизу окна.
    pub show_hints: bool,

    // --- Поведение ---
    pub max_items: usize,
    pub history_mib: u32,
    pub store_images: bool,
    /// Картинки больше этого (МБ, PNG) не сохраняются.
    pub max_image_mb: f64,
    /// После выбора записи сразу нажать Ctrl+V в окне, где был фокус.
    pub auto_paste: bool,
    /// Прятать окно, когда оно теряет фокус (в bspwm — как только курсор уходит).
    pub hide_on_focus_out: bool,
    /// Прятать окно при клике мимо него.
    pub hide_on_click_outside: bool,
    /// Закреплённые записи — всегда сверху.
    pub pinned_on_top: bool,
    /// Вставленная запись поднимается наверх списка.
    pub move_used_to_top: bool,
    /// Разделитель при объединении нескольких записей (\n — перевод строки).
    pub join_separator: String,
    /// Языки распознавания текста на картинках (Tesseract), через «+».
    pub ocr_langs: String,
    /// Переводить Ctrl+V в текстовую вставку для скопированных файлов.
    pub terminal_file_ctrl_v: bool,
    /// Прикреплять PNG через Ctrl+V в терминальных агентах.
    pub terminal_image_ctrl_v: bool,
    /// Файлы в терминал — путями через пробел, в кавычках, где нужно.
    pub terminal_quote_paths: bool,
    /// Классы окон-терминалов: в них вставка через Ctrl+Shift+V.
    pub terminal_classes: Vec<String>,
    /// Из этих программ буфер не запоминается (менеджеры паролей и т.п.).
    pub ignore_classes: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            wallpaper: String::new(),
            wallpaper_blur: 0.0,
            dim: 0.35,
            opacity: 0.86,
            card_opacity: 0.55,
            font_family: String::new(),
            font_size: 10.5,
            mono_items: false,
            // Catppuccin Mocha + акцент пользователя
            accent: "#ff99cc".into(),
            text_color: "#cdd6f4".into(),
            bg_color: "#1e1e2e".into(),
            card_color: "#313244".into(),
            radius: 14.0,
            width: 640,
            height: 800,
            position: Position::Center,
            preview_lines: 4,
            thumb_height: 150,
            show_meta: true,
            image_link_button: false,
            animations: true,
            kind_style: KindStyle::StripeIcon,
            // Catppuccin Mocha: lavender, peach, green
            kind_text_color: "#b4befe".into(),
            kind_image_color: "#fab387".into(),
            kind_files_color: "#a6e3a1".into(),
            kind_icon_pos: IconPos::Top,
            kind_icon_size: 14,
            stripe_width: 3,
            col_pin: false,
            col_edit: false,
            col_paste: false,
            col_delete: false,
            col_menu: true,
            column_layout: ColumnLayout::Vertical,
            column_on_hover: false,
            button_icon_size: 16,
            last_pos: None,
            place_pin: None,
            place_edit: None,
            place_paste: None,
            place_delete: None,
            show_hints: true,
            max_items: 500,
            history_mib: 0,
            store_images: true,
            max_image_mb: 25.0,
            auto_paste: true,
            // окно не прячется, когда курсор уходит (bspwm: фокус следует за мышью)
            hide_on_focus_out: false,
            hide_on_click_outside: true,
            pinned_on_top: true,
            move_used_to_top: true,
            join_separator: "\\n".into(),
            ocr_langs: "rus+eng".into(),
            terminal_file_ctrl_v: true,
            terminal_image_ctrl_v: true,
            terminal_quote_paths: true,
            terminal_classes: [
                "Alacritty", "ghostty", "com.mitchellh.ghostty", "kitty", "XTerm", "URxvt",
                "st-256color", "org.wezfurlong.wezterm", "foot", "Gnome-terminal", "konsole",
                "Tilix", "terminator",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
            ignore_classes: ["KeePassXC", "keepassxc", "Bitwarden", "1Password"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    Read,
    Invalid,
    Write,
}

impl ConfigError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Read => "Нет доступа к config.json. Захват и автосохранение отключены.",
            Self::Invalid => "Исправьте JSON в config.json. Захват и автосохранение отключены.",
            Self::Write => "Настройки не сохранены. Проверьте доступ к каталогу и повторите запись.",
        }
    }
}

impl Config {
    pub fn dir() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("copyboard")
    }

    pub fn path() -> PathBuf {
        Self::dir().join("config.json")
    }

    pub fn load() -> Result<Self, ConfigError> {
        Self::read_at(&Self::path())
    }

    fn read_at(path: &std::path::Path) -> Result<Self, ConfigError> {
        let data = match std::fs::read(path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() => {
                return Ok(Self::default());
            }
            Err(_) => return Err(ConfigError::Read),
        };
        let mut cfg: Self = serde_json::from_slice(&data).map_err(|_| ConfigError::Invalid)?;
        cfg.migrate();
        Ok(cfg)
    }

    /// Перенос прежних мест кнопок: «в колонке справа» → кнопка в колонке.
    fn migrate(&mut self) {
        for (old, col) in [
            (self.place_pin.take(), &mut self.col_pin),
            (self.place_edit.take(), &mut self.col_edit),
            (self.place_paste.take(), &mut self.col_paste),
            (self.place_delete.take(), &mut self.col_delete),
        ] {
            if old == Some(Place::Column) {
                *col = true;
            }
        }
    }

    pub fn save(&self) -> Result<(), ConfigError> {
        self.write_at(&Self::path())
    }

    fn write_at(&self, path: &std::path::Path) -> Result<(), ConfigError> {
        use gtk4::glib;
        // Файл мог повредиться и после запуска демона.
        Self::read_at(path)?;
        if path.is_symlink() {
            return Err(ConfigError::Write);
        }
        let data = serde_json::to_vec_pretty(self).map_err(|_| ConfigError::Write)?;
        let dir = path.parent().ok_or(ConfigError::Write)?;
        std::fs::create_dir_all(dir).map_err(|_| ConfigError::Write)?;
        glib::file_set_contents_full(path, &data, glib::FileSetContentsFlags::CONSISTENT, 0o600)
            .map_err(|_| ConfigError::Write)
    }

    /// Разделитель с раскрытыми \n и \t.
    pub fn separator(&self) -> String {
        self.join_separator.replace("\\n", "\n").replace("\\t", "\t")
    }

    pub fn is_terminal(&self, class: &str) -> bool {
        self.terminal_classes.iter().any(|c| c.eq_ignore_ascii_case(class))
    }

    pub fn is_ignored(&self, class: &str) -> bool {
        !class.is_empty() && self.ignore_classes.iter().any(|c| c.eq_ignore_ascii_case(class))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_recovery() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("cb-cfg-{}-{}", std::process::id(), crate::store::now()));
        let path = dir.join("config.json");
        let mut cfg = Config::read_at(&path).unwrap();
        cfg.width = 731;
        cfg.write_at(&path).unwrap();
        assert_eq!(Config::read_at(&path).unwrap().width, 731);
        fs::write(&path, b"{broken").unwrap();
        assert_eq!(cfg.write_at(&path), Err(ConfigError::Invalid));
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(matches!(Config::read_at(&path), Err(ConfigError::Read)));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn migrate_old_buttons() {
        let mut c: Config = serde_json::from_str(
            r#"{"actions_mode":"always","place_paste":"column","place_pin":"hover","place_menu":"column"}"#,
        )
        .unwrap();
        c.migrate();
        assert!(c.col_paste && !c.col_pin && c.col_menu);
        // старые поля не пишутся обратно
        let out = serde_json::to_string(&c).unwrap();
        assert!(!out.contains("place_") && !out.contains("actions_mode"));
    }
}
