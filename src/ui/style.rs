//! CSS окна из настроек. Пересобирается при каждой правке в «Настройках».

use crate::config::Config;

/// «#ff99cc» → (255, 153, 204).
pub fn rgb(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    if h.len() >= 6 { (p(0), p(2), p(4)) } else { (0, 0, 0) }
}

fn rgba(hex: &str, a: f64) -> String {
    let (r, g, b) = rgb(hex);
    format!("rgba({r},{g},{b},{:.3})", a.clamp(0.0, 1.0))
}

/// Смесь двух цветов: t = 0 → a, t = 1 → b.
fn mix(a: &str, b: &str, t: f64, alpha: f64) -> String {
    let (ar, ag, ab) = rgb(a);
    let (br, bg, bb) = rgb(b);
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round() as u8;
    format!("rgba({},{},{},{:.3})", m(ar, br), m(ag, bg), m(ab, bb), alpha.clamp(0.0, 1.0))
}

// Catppuccin Mocha: второй цвет градиентов
const LAVENDER: &str = "#b4befe";
const RED: &str = "#f38ba8";

pub fn css(c: &Config) -> String {
    let accent = &c.accent;
    let text = &c.text_color;
    let bg = &c.bg_color;
    let card = &c.card_color;
    let r = c.radius;
    let r_card = (r * 0.8).round();
    let r_btn = (r * 0.6).round().max(6.0);
    let font = if c.font_family.trim().is_empty() {
        // современный гротеск, если есть; иначе системный
        "font-family: \"Adwaita Sans\", \"Inter\", \"Cantarell\", \"Noto Sans\", sans-serif;".to_string()
    } else {
        format!("font-family: \"{}\";", c.font_family.replace('"', ""))
    };
    let (ar, ag, ab) = rgb(accent);
    // тёмный текст на акценте, если акцент светлый
    let on_accent = if 0.299 * ar as f64 + 0.587 * ag as f64 + 0.114 * ab as f64 > 150.0 {
        "#11111b"
    } else {
        "#ffffff"
    };
    let op = c.opacity;
    let co = c.card_opacity;

    format!(
        r#"
window.copyboard {{ background: transparent; color: {text}; font-size: {fs}pt; {font} }}
window.copyboard .frame {{ border-radius: {r}px; }}
window.copyboard .bg {{
  background-color: {bg_mid};
  background-image: linear-gradient(160deg, {bg_top} 0%, {bg_mid} 45%, {bg_low} 100%);
  border-radius: {r}px;
  border: 1px solid {edge};
  box-shadow: inset 0 1px {inner};
}}
window.copyboard .wall {{ opacity: {wall_op}; filter: blur({blur}px); }}
window.copyboard .dim {{ background-color: rgba(0,0,0,{dim:.3}); border-radius: {r}px; }}

window.copyboard label {{ color: {text}; }}
window.copyboard .dimmed, window.copyboard .meta {{ color: {sub}; }}
window.copyboard .meta {{ font-size: 0.84em; }}
window.copyboard .title {{ font-weight: 700; font-size: 1.12em; }}
window.copyboard .section {{
  font-weight: 700; font-size: 0.78em; letter-spacing: 1px; color: {accent};
  margin-top: 14px; margin-bottom: 2px;
}}
window.copyboard .info {{ color: {faint}; font-size: 0.85em; }}

/* шапка */
window.copyboard .topbar {{ min-height: 2.2em; }}
window.copyboard .brand {{ font-weight: 800; font-size: 1.12em; letter-spacing: 0.3px; }}
window.copyboard .brand-dot {{
  min-width: 10px; min-height: 10px; border-radius: 99px;
  background-image: linear-gradient(135deg, {accent}, {lavender});
  box-shadow: 0 0 10px {accent_glow};
}}
window.copyboard button.tool, window.copyboard menubutton.tool > button {{
  background: transparent; min-width: 2.1em; min-height: 2.1em; padding: 0;
  border-radius: 99px; color: {sub}; font-weight: 700;
}}
window.copyboard button.tool:hover, window.copyboard menubutton.tool > button:hover {{ background: {hover}; color: {text}; }}
window.copyboard button.tool:checked, window.copyboard menubutton.tool > button:checked {{ background: {accent_sel}; color: {accent}; }}
window.copyboard .tool image, window.copyboard .tool label {{ color: inherit; }}
window.copyboard button.tool.danger:hover {{ background: {red_soft}; color: {red}; }}

/* поиск */
window.copyboard entry {{
  background-color: {field}; color: {text}; min-height: 2.3em;
  border-radius: {r_btn}px; border: 1px solid {edge}; box-shadow: none; padding: 0 12px;
  transition: border-color 150ms, box-shadow 150ms, background-color 150ms;
}}
window.copyboard entry.search {{ min-height: 2.7em; border-radius: 99px; padding: 0 16px; }}
window.copyboard entry:focus-within {{
  border-color: {accent_soft}; background-color: {field_focus};
  box-shadow: 0 0 0 3px {accent_glow}; outline: none;
}}
window.copyboard entry > text > placeholder {{ color: {faint}; }}
window.copyboard entry > text > selection, window.copyboard textview > text > selection {{ background-color: {accent_soft}; color: {text}; }}
window.copyboard entry image {{ color: {sub}; }}
window.copyboard spinbutton, window.copyboard dropdown > button, window.copyboard textview {{
  background-color: {field}; color: {text}; border-radius: {r_btn}px; border: 1px solid {edge}; box-shadow: none;
}}
window.copyboard textview > text {{ background: transparent; color: {text}; caret-color: {accent}; }}
window.copyboard .editor {{ padding: 6px; }}
window.copyboard .mono, window.copyboard .mono text {{ font-family: "JetBrains Mono", monospace; }}

/* кнопки */
window.copyboard button {{
  background: {btn}; color: {text}; border: none; box-shadow: none;
  border-radius: {r_btn}px; min-height: 2em; min-width: 2em; padding: 2px 12px;
  transition: background-color 120ms, color 120ms;
}}
window.copyboard button.image-button {{ padding: 2px 6px; }}
window.copyboard button:hover {{ background: {hover}; }}
window.copyboard button:active, window.copyboard button:checked {{ background: {accent}; color: {on_accent}; }}
window.copyboard button:checked label, window.copyboard button:checked image {{ color: {on_accent}; }}
window.copyboard button.suggested {{
  background-image: linear-gradient(135deg, {accent}, {accent_2});
  color: {on_accent}; font-weight: 700;
}}
window.copyboard button.suggested label {{ color: {on_accent}; }}
window.copyboard button.suggested:hover {{ box-shadow: 0 2px 12px {accent_glow}; }}
window.copyboard button.danger:hover {{ background: {red_soft}; color: {red}; }}
window.copyboard button.flat {{ background: transparent; }}

/* фильтры-чипы */
window.copyboard .chips button {{
  border-radius: 99px; padding: 0 14px; min-height: 1.9em; font-size: 0.92em;
  background: {chip_bg}; color: {sub}; font-weight: 600;
}}
window.copyboard .chips button:hover {{ color: {text}; background: {hover}; }}
window.copyboard .chips button:checked {{ background: {accent}; color: {on_accent}; }}

/* карточки */
window.copyboard list {{ background: transparent; }}
window.copyboard row.card {{
  background-color: {cardc};
  border-radius: {r_card}px; margin: 4px 2px; padding: 11px 12px;
  border: 1px solid {edge_soft}; outline: none;
  transition: background-color 140ms, box-shadow 140ms, border-color 140ms;
}}
/* удаление: уезжает вправо, затем схлопывается */
window.copyboard row.card.leaving {{
  opacity: 0; transform: translateX(280px);
  transition: opacity 190ms ease-in, transform 190ms ease-in;
}}
window.copyboard row.card.collapsing {{
  margin-top: 0; margin-bottom: 0; padding-top: 0; padding-bottom: 0; border-width: 0;
  transition: margin 170ms ease-out, padding 170ms ease-out;
}}
window.copyboard row.card:hover {{ background-color: {card_hover}; border-color: {edge}; }}
window.copyboard row.card:selected {{
  background-color: {card_hover}; border-color: {accent_soft};
  box-shadow: 0 0 0 1px {accent_soft}, 0 4px 18px {shadow};
}}
window.copyboard row.card:selected label {{ color: {text}; }}
window.copyboard row.card.checked {{ background-color: {accent_sel}; border-color: {accent_soft}; }}
window.copyboard row.card.checked:selected {{ border-color: {accent}; }}

/* тип записи: полоска слева, значок у первой строки / в подписи, или плитка */
window.copyboard row.card .stripe {{
  min-width: {stripe_w}px; border-radius: 99px; margin: 2px 0 2px -4px;
  transition: background-color 140ms, box-shadow 140ms;
}}
window.copyboard row.card.k-text .stripe {{ background-color: {k_text_stripe}; }}
window.copyboard row.card.k-image .stripe {{ background-color: {k_image_stripe}; }}
window.copyboard row.card.k-files .stripe {{ background-color: {k_files_stripe}; }}
window.copyboard row.card.checked .stripe {{ background-color: {accent}; box-shadow: 0 0 8px {accent_glow}; }}
window.copyboard .kind-icon {{ -gtk-icon-size: {kind_sz}px; opacity: 0.9; }}
/* высота первой строки текста: значок встаёт вровень с ней */
window.copyboard .kind-top {{ min-height: 1.45em; margin-right: -2px; }}
window.copyboard row.k-text .kind-icon {{ color: {k_text}; }}
window.copyboard row.k-image .kind-icon {{ color: {k_image}; }}
window.copyboard row.k-files .kind-icon {{ color: {k_files}; }}
window.copyboard row.checked .kind-icon {{ color: {accent}; opacity: 1; }}
window.copyboard .chip {{
  min-width: {chip_sz}px; min-height: {chip_sz}px; border-radius: {r_btn}px; margin-top: 1px;
  transition: background-color 140ms;
}}
window.copyboard .chip image {{ -gtk-icon-size: {kind_sz}px; color: inherit; }}
window.copyboard row.k-text .chip {{ background-color: {k_text_soft}; color: {k_text}; }}
window.copyboard row.k-image .chip {{ background-color: {k_image_soft}; color: {k_image}; }}
window.copyboard row.k-files .chip {{ background-color: {k_files_soft}; color: {k_files}; }}
window.copyboard row.checked .chip {{ background-color: {accent}; color: {on_accent}; }}
window.copyboard .pin-mark {{ color: {accent}; -gtk-icon-size: 12px; }}

/* кнопки записи: всплывающая пилюля (act-hover / act-selected / act-always) */
window.copyboard row.card .actions {{
  opacity: 0; transition: opacity 140ms;
  background-color: {pill_solid}; border-radius: 99px; padding: 1px 3px; border: 1px solid {edge};
  box-shadow: 0 2px 10px {shadow}, -16px 0 16px -2px {pill_solid};
}}
window.copyboard row.card:hover .actions,
window.copyboard row.card.menu-open .actions,
window.copyboard row.card.act-selected:selected .actions,
window.copyboard row.card.act-always .actions {{ opacity: 1; }}
window.copyboard row.card .actions button,
window.copyboard row.card .side-actions button {{
  background: transparent; min-height: {btn_box}px; min-width: {btn_box}px; padding: 0; border-radius: 99px; color: {sub};
}}
window.copyboard row.card .actions button image,
window.copyboard row.card .side-actions button image {{ color: inherit; -gtk-icon-size: {btn_sz}px; }}
window.copyboard row.card .actions button:hover,
window.copyboard row.card .side-actions button:hover {{ background: {hover}; color: {text}; }}
window.copyboard row.card .actions button.on,
window.copyboard row.card .side-actions button.on {{ color: {accent}; }}
/* колонка справа: видна всегда (или при наведении — col-hover) */
window.copyboard row.card .side-actions {{ margin: -3px -4px -3px 0; transition: opacity 140ms; }}
window.copyboard row.card.col-hover .side-actions {{ opacity: 0; }}
window.copyboard row.card.col-hover:hover .side-actions,
window.copyboard row.card.col-hover:selected .side-actions,
window.copyboard row.card.col-hover.menu-open .side-actions {{ opacity: 1; }}
/* подсказка «⋮»: видна в покое, при наведении на её месте раскрывается пилюля */
window.copyboard row.card .more-hint {{
  color: {sub}; background-color: {hint_bg}; border: 1px solid {edge_soft};
  border-radius: 99px; padding: 2px 7px; margin: 3px 6px 0 0;
  -gtk-icon-size: 14px; opacity: 0.9; transition: opacity 140ms;
}}
window.copyboard row.card:hover .more-hint,
window.copyboard row.card.menu-open .more-hint,
window.copyboard row.card.act-selected:selected .more-hint {{ opacity: 0; }}
window.copyboard .thumb {{ border-radius: {r_btn}px; }}
window.copyboard .placeholder {{ color: {faint}; font-size: 1.05em; padding: 48px 20px; }}

/* панель выделенных */
window.copyboard .selbar {{
  background-color: {pill}; border-radius: {r_card}px; padding: 10px;
  border: 1px solid {accent_soft}; box-shadow: 0 -4px 20px {shadow};
}}
window.copyboard .sel-count {{ font-weight: 700; color: {accent}; }}

window.copyboard .toast {{
  background-color: rgba(17,17,27,0.95); border-radius: 99px; padding: 6px 8px 6px 18px;
  border: 1px solid {accent_soft}; margin-bottom: 18px; box-shadow: 0 6px 24px {shadow};
}}

/* настройки */
window.copyboard .settings-row {{ padding: 6px 10px; border-radius: {r_btn}px; }}
window.copyboard .settings-row:hover {{ background-color: {hover_soft}; }}
window.copyboard scale trough {{ background-color: {field}; border-radius: 99px; min-height: 6px; }}
window.copyboard scale highlight {{ background-image: linear-gradient(90deg, {accent_2}, {accent}); border-radius: 99px; }}
window.copyboard scale slider {{ background-color: {text}; border-radius: 99px; min-width: 16px; min-height: 16px; border: none; box-shadow: 0 1px 4px {shadow}; }}
window.copyboard scale value {{ color: {sub}; }}
window.copyboard switch {{ background-color: {field}; border-radius: 99px; border: none; }}
window.copyboard switch:checked {{ background-color: {accent}; }}
window.copyboard switch slider {{ background-color: {text}; border-radius: 99px; border: none; box-shadow: none; }}
window.copyboard checkbutton check {{ background-color: {field}; border: 1px solid {edge}; border-radius: 6px; color: {on_accent}; }}
window.copyboard checkbutton check:checked {{ background-color: {accent}; border-color: {accent}; }}
window.copyboard scrollbar {{ background: transparent; }}
window.copyboard scrollbar slider {{ background-color: {faint}; min-width: 4px; border-radius: 99px; }}
window.copyboard scrollbar slider:hover {{ background-color: {accent_soft}; }}
window.copyboard separator {{ background-color: {edge}; }}

/* всплывающие окна и подсказки */
popover.copyboard-pop, popover.menu, tooltip {{ font-size: {fs_small}pt; {font} }}
popover.copyboard-pop > contents, popover.menu > contents {{
  background-color: {pop}; color: {text}; border-radius: {r_card}px;
  border: 1px solid {edge}; box-shadow: 0 10px 30px {shadow}; padding: 6px;
}}
popover.copyboard-pop .help {{ padding: 10px 12px; }}
popover.copyboard-pop .help-title {{ font-weight: 800; color: {accent}; margin-bottom: 4px; }}
popover.copyboard-pop .kbd {{
  font-family: "JetBrains Mono", monospace; font-size: 0.82em; color: {text};
  background-color: {field}; border: 1px solid {edge}; border-radius: 6px; padding: 1px 7px;
}}
popover.copyboard-pop .help-desc {{ color: {sub}; }}
popover.menu modelbutton {{ color: {text}; border-radius: 8px; padding: 6px 10px; }}
popover.menu modelbutton:hover, popover.menu modelbutton:selected {{ background-color: {accent_sel}; }}
popover.menu label.title, popover.menu .title {{ color: {accent}; font-weight: 700; }}
tooltip {{
  background-color: {pop}; border-radius: 10px; border: 1px solid {accent_soft};
  box-shadow: 0 6px 20px {shadow};
}}
tooltip > box {{ padding: 2px 4px; }}
tooltip label {{ color: {text}; }}
"#,
        fs = c.font_size,
        fs_small = (c.font_size * 0.92 * 10.0).round() / 10.0,
        bg_top = mix(bg, card, 0.45, op),
        bg_mid = rgba(bg, op),
        bg_low = mix(bg, "#000000", 0.35, op),
        edge = rgba(text, 0.10),
        edge_soft = rgba(text, 0.05),
        inner = rgba("#ffffff", 0.06),
        wall_op = op.max(0.05),
        blur = c.wallpaper_blur.round(),
        dim = c.dim.clamp(0.0, 1.0),
        sub = rgba(text, 0.68),
        faint = rgba(text, 0.38),
        accent_2 = mix(accent, LAVENDER, 0.45, 1.0),
        accent_soft = rgba(accent, 0.55),
        accent_glow = rgba(accent, 0.25),
        accent_sel = rgba(accent, 0.15),
        hover = rgba(text, 0.09),
        hover_soft = rgba(text, 0.04),
        lavender = LAVENDER,
        k_text = &c.kind_text_color,
        k_image = &c.kind_image_color,
        k_files = &c.kind_files_color,
        k_text_stripe = rgba(&c.kind_text_color, 0.75),
        k_image_stripe = rgba(&c.kind_image_color, 0.75),
        k_files_stripe = rgba(&c.kind_files_color, 0.75),
        k_text_soft = rgba(&c.kind_text_color, 0.14),
        k_image_soft = rgba(&c.kind_image_color, 0.14),
        k_files_soft = rgba(&c.kind_files_color, 0.14),
        hint_bg = rgba(text, 0.10),
        stripe_w = c.stripe_width.clamp(1, 12),
        kind_sz = c.kind_icon_size.clamp(8, 48),
        chip_sz = c.kind_icon_size.clamp(8, 48) + 16,
        btn_sz = c.button_icon_size.clamp(10, 40),
        btn_box = c.button_icon_size.clamp(10, 40) + 12,
        red = RED,
        red_soft = rgba(RED, 0.18),
        field = rgba(card, (co + 0.12).min(1.0)),
        field_focus = rgba(card, (co + 0.25).min(1.0)),
        btn = rgba(card, (co + 0.1).min(1.0)),
        chip_bg = rgba(card, (co * 0.8).min(1.0)),
        cardc = rgba(card, co * 0.75),
        card_hover = rgba(card, (co + 0.15).min(1.0)),
        pill = mix(bg, card, 0.3, 0.96),
        pill_solid = mix(bg, card, 0.35, 1.0),
        shadow = "rgba(0,0,0,0.35)",
        pop = mix(bg, card, 0.15, 0.98),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn rgb_parse() {
        assert_eq!(super::rgb("#ff99cc"), (255, 153, 204));
        assert_eq!(super::rgb("bad"), (0, 0, 0));
    }
}
