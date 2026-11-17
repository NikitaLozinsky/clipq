//! Чтение буфера обмена (что именно скопировали) и сборка содержимого для вставки.

use crate::fmt;
use anyhow::{Result, anyhow};
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};

pub enum Captured {
    Text { text: String, html: Option<String> },
    Image { png: Vec<u8> },
    Files { uris: Vec<String> },
}

/// Менеджеры паролей помечают секреты этим форматом — такие копии не храним.
const SECRET_HINTS: [&str; 2] = ["x-kde-passwordManagerHint", "x-kde-passwordmanagerhint"];
/// HTML больше этого не сохраняем (огромные страницы).
const MAX_HTML: usize = 4 * 1024 * 1024;

async fn read_bytes(cb: &gdk::Clipboard, mime: &str) -> Result<Vec<u8>> {
    let (stream, _) = cb.read_future(&[mime], glib::Priority::DEFAULT).await?;
    let out = gio::MemoryOutputStream::new_resizable();
    out.splice_future(
        &stream,
        gio::OutputStreamSpliceFlags::CLOSE_SOURCE | gio::OutputStreamSpliceFlags::CLOSE_TARGET,
        glib::Priority::DEFAULT,
    )
    .await?;
    Ok(out.steal_as_bytes().to_vec())
}

/// Байты → строка: UTF-8 или UTF-16 с BOM (так отдаёт HTML старый Firefox).
fn decode(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u: Vec<u16> =
            bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(bytes).trim_end_matches('\0').to_string()
}

fn parse_uris(s: &str) -> Vec<String> {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| l.starts_with("file://"))
        .map(String::from)
        .collect()
}

/// Прочитать текущее содержимое буфера. None — пусто или секрет.
pub async fn read(cb: &gdk::Clipboard, want_images: bool) -> Option<Captured> {
    let formats = cb.formats();
    let mimes: Vec<String> = formats.mime_types().iter().map(|m| m.to_string()).collect();
    if mimes.iter().any(|m| SECRET_HINTS.contains(&m.as_str())) {
        return None;
    }

    // Файлы из файлового менеджера
    if mimes.iter().any(|m| m == "text/uri-list")
        && let Ok(b) = read_bytes(cb, "text/uri-list").await
    {
        let uris = parse_uris(&decode(&b));
        if !uris.is_empty() {
            return Some(Captured::Files { uris });
        }
    }
    if mimes.iter().any(|m| m == "x-special/gnome-copied-files")
        && let Ok(b) = read_bytes(cb, "x-special/gnome-copied-files").await
    {
        let uris = parse_uris(&decode(&b));
        if !uris.is_empty() {
            return Some(Captured::Files { uris });
        }
    }

    // Текст (если есть и текст, и картинка — например, LibreOffice — это текст)
    if formats.contains_type(glib::Type::STRING)
        && let Ok(Some(text)) = cb.read_text_future().await
        && !text.trim().is_empty()
    {
        let mut html = None;
        if mimes.iter().any(|m| m == "text/html")
            && let Ok(b) = read_bytes(cb, "text/html").await
            && b.len() <= MAX_HTML
        {
            let h = decode(&b);
            if !h.trim().is_empty() {
                html = Some(h);
            }
        }
        return Some(Captured::Text { text: text.to_string(), html });
    }

    if !want_images {
        return None;
    }
    // Картинка: PNG как есть, иначе через текстуру GDK
    if mimes.iter().any(|m| m == "image/png")
        && let Ok(png) = read_bytes(cb, "image/png").await
        && !png.is_empty()
    {
        return Some(Captured::Image { png });
    }
    if formats.contains_type(gdk::Texture::static_type())
        && let Ok(Some(tex)) = cb.read_texture_future().await
    {
        return Some(Captured::Image { png: tex.save_to_png_bytes().to_vec() });
    }

    // Только HTML без текста
    if mimes.iter().any(|m| m == "text/html")
        && let Ok(b) = read_bytes(cb, "text/html").await
    {
        let h = decode(&b);
        let text = fmt::html_to_text(&h);
        if !text.trim().is_empty() {
            return Some(Captured::Text { text, html: Some(h) });
        }
    }
    None
}

/// Миниатюра и размеры картинки (вызывать в фоновом потоке).
pub fn thumbnail(png: &[u8], max_h: u32) -> Result<(Vec<u8>, i64, i64)> {
    let img = image::load_from_memory(png)?;
    let (w, h) = (img.width(), img.height());
    let th = max_h.max(64) * 2;
    let thumb = if h > th || w > th * 3 { img.thumbnail(th * 3, th) } else { img };
    let mut out = std::io::Cursor::new(Vec::new());
    thumb.write_to(&mut out, image::ImageFormat::Png)?;
    Ok((out.into_inner(), w as i64, h as i64))
}

pub fn provider_text(text: &str, html: Option<&str>) -> gdk::ContentProvider {
    let mut parts = Vec::new();
    if let Some(h) = html {
        let doc = fmt::html_document(h);
        parts.push(gdk::ContentProvider::for_bytes(
            "text/html",
            &glib::Bytes::from_owned(doc.into_bytes()),
        ));
    }
    parts.push(gdk::ContentProvider::for_value(&text.to_value()));
    gdk::ContentProvider::new_union(&parts)
}

pub fn provider_image(png: Vec<u8>) -> Result<gdk::ContentProvider> {
    let bytes = glib::Bytes::from_owned(png);
    let tex = gdk::Texture::from_bytes(&bytes).map_err(|e| anyhow!("картинка: {e}"))?;
    Ok(gdk::ContentProvider::new_union(&[
        gdk::ContentProvider::for_bytes("image/png", &bytes),
        gdk::ContentProvider::for_value(&tex.to_value()),
    ]))
}

pub fn provider_files(uris: &[String]) -> gdk::ContentProvider {
    let list = uris.join("\r\n") + "\r\n";
    let gnome = format!("copy\n{}", uris.join("\n"));
    let paths: Vec<String> = uris.iter().map(|u| crate::store::uri_to_path(u)).collect();
    gdk::ContentProvider::new_union(&[
        gdk::ContentProvider::for_bytes("text/uri-list", &glib::Bytes::from_owned(list.into_bytes())),
        gdk::ContentProvider::for_bytes(
            "x-special/gnome-copied-files",
            &glib::Bytes::from_owned(gnome.into_bytes()),
        ),
        gdk::ContentProvider::for_value(&paths.join("\n").to_value()),
    ])
}
