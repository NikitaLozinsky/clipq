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
}

impl Position {
    pub const ALL: [Position; 3] = [Position::Center, Position::Cursor, Position::Top];
    pub fn label(self) -> &'static str {
        match self {
            Position::Center => "По центру экрана",
            Position::Cursor => "У курсора мыши",
            Position::Top => "Сверху по центру",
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

/// Когда появляются всплывающие кнопки (пилюля в правом верхнем углу).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ActionsMode {
    /// При наведении мыши.
    #[default]
    Hover,
    /// При наведении и у выбранной записи.
    Selected,
    /// Всегда.
    Always,
    /// Старое значение «колонкой справа»: при загрузке кнопки переносятся в колонку.
    Side,
}

impl ActionsMode {
    pub const ALL: [ActionsMode; 3] = [ActionsMode::Hover, ActionsMode::Selected, ActionsMode::Always];
    pub fn label(self) -> &'static str {
        match self {
            ActionsMode::Hover | ActionsMode::Side => "При наведении",
            ActionsMode::Selected => "При наведении и у выбранной",
            ActionsMode::Always => "Всегда",
        }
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

/// Куда поставить кнопку записи.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    /// В колонку справа — видна всегда.
    Column,
    /// Во всплывающие кнопки (при наведении).
    #[default]
    Hover,
    /// Не показывать (остаются клавиши и меню ПКМ).
    Hidden,
}

impl Place {
    pub const ALL: [Place; 3] = [Place::Column, Place::Hover, Place::Hidden];
    pub fn label(self) -> &'static str {
        match self {
            Place::Column => "В колонке справа",
            Place::Hover => "Всплывает при наведении",
            Place::Hidden => "Не показывать",
        }
    }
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
    /// Когда появляются всплывающие кнопки.
    pub actions_mode: ActionsMode,
    /// Значок «⋮» в углу карточки — подсказка, что при наведении появятся кнопки.
    pub actions_hint: bool,
    /// Куда ставить каждую кнопку: колонка справа, всплывающие, не показывать.
    pub place_pin: Place,
    pub place_edit: Place,
    pub place_paste: Place,
    pub place_menu: Place,
    pub place_delete: Place,
    /// Колонка кнопок: столбиком или в строку.
    pub column_layout: ColumnLayout,
    /// Колонку показывать только при наведении (иначе — всегда).
    pub column_on_hover: bool,
    /// Размер значков на кнопках записи, px.
    pub button_icon_size: i32,
    /// Старые переключатели кнопок (до place_*): только для переноса.
    #[serde(skip_serializing)]
    pub btn_pin: Option<bool>,
    #[serde(skip_serializing)]
    pub btn_edit: Option<bool>,
    #[serde(skip_serializing)]
    pub btn_paste: Option<bool>,
    #[serde(skip_serializing)]
    pub btn_delete: Option<bool>,
    /// Подсказки по клавишам внизу окна.
    pub show_hints: bool,

    // --- Поведение ---
    pub max_items: usize,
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
    /// Картинку в терминал вставлять через Ctrl+V: так её прикрепляют ИИ-агенты (Claude Code, Codex).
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
            animations: true,
            kind_style: KindStyle::StripeIcon,
            // Catppuccin Mocha: lavender, peach, green
            kind_text_color: "#b4befe".into(),
            kind_image_color: "#fab387".into(),
            kind_files_color: "#a6e3a1".into(),
            kind_icon_pos: IconPos::Top,
            kind_icon_size: 14,
            stripe_width: 3,
            actions_mode: ActionsMode::Hover,
            actions_hint: true,
            place_pin: Place::Hover,
            place_edit: Place::Hover,
            place_paste: Place::Hover,
            place_menu: Place::Hidden,
            place_delete: Place::Hover,
            column_layout: ColumnLayout::Vertical,
            column_on_hover: false,
            button_icon_size: 16,
            btn_pin: None,
            btn_edit: None,
            btn_paste: None,
            btn_delete: None,
            show_hints: true,
            max_items: 500,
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

impl Config {
    pub fn dir() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("copyboard")
    }

    pub fn path() -> PathBuf {
        Self::dir().join("config.json")
    }

    pub fn load() -> Self {
        let mut c: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        c.migrate();
        c
    }

    /// Перенос старых настроек кнопок: btn_* = false → «не показывать», «колонкой справа» → колонка.
    fn migrate(&mut self) {
        let side = self.actions_mode == ActionsMode::Side;
        for (old, place) in [
            (self.btn_pin.take(), &mut self.place_pin),
            (self.btn_edit.take(), &mut self.place_edit),
            (self.btn_paste.take(), &mut self.place_paste),
            (self.btn_delete.take(), &mut self.place_delete),
        ] {
            if old == Some(false) {
                *place = Place::Hidden;
            } else if side && *place == Place::Hover {
                *place = Place::Column;
            }
        }
        if side {
            self.actions_mode = ActionsMode::Hover;
        }
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(Self::dir());
        if let Ok(s) = serde_json::to_string_pretty(self) {
            // через временный файл, чтобы не оставить обрезанный конфиг
            let tmp = Self::dir().join("config.json.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, Self::path());
            }
        }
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
    fn migrate_old_buttons() {
        let mut c: Config =
            serde_json::from_str(r#"{"actions_mode":"side","btn_edit":false,"btn_pin":true}"#).unwrap();
        c.migrate();
        assert_eq!(c.place_edit, Place::Hidden);
        assert_eq!(c.place_pin, Place::Column);
        assert_eq!(c.place_delete, Place::Column);
        assert_eq!(c.place_menu, Place::Hidden);
        assert_eq!(c.actions_mode, ActionsMode::Hover);
        // старые поля не пишутся обратно
        assert!(!serde_json::to_string(&c).unwrap().contains("btn_"));
    }
}
