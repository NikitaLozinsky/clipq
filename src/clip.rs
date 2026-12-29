//! Чтение буфера обмена (что именно скопировали) и сборка содержимого для вставки.

use crate::fmt;
use anyhow::{Result, anyhow};
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};

pub enum Captured {
    Text { text: String, html: Option<String> },
    Image { png: Vec<u8> },
    Files { uris: Vec<String>, copy: bool },
}

/// Менеджеры паролей помечают секреты этим форматом — такие копии не храним.
const SECRET_HINTS: [&str; 2] = ["x-kde-passwordManagerHint", "x-kde-passwordmanagerhint"];
/// HTML больше этого не сохраняем (огромные страницы).
const MAX_HTML: usize = 4 * 1024 * 1024;

const MAX_TEXT: usize = 16 * 1024 * 1024;
const MAX_SIDE: u32 = 16384;
const MAX_DECODED: u64 = 128 * 1024 * 1024;

async fn read_limited(stream: &impl IsA<gio::InputStream>, limit: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    loop {
        let count = (limit - data.len()).min(65535) + 1;
        let chunk = stream.read_bytes_future(count, glib::Priority::DEFAULT).await
            .map_err(|_| anyhow!("ошибка чтения"))?;
        if chunk.is_empty() {
            return Ok(data);
        }
        anyhow::ensure!(chunk.len() <= limit - data.len(), "превышен лимит размера");
        data.extend_from_slice(&chunk);
    }
}

async fn read_bytes(cb: &gdk::Clipboard, mime: &str, limit: usize) -> Result<Vec<u8>> {
    let (stream, _) = cb.read_future(&[mime], glib::Priority::DEFAULT).await
        .map_err(|_| anyhow!("не удалось открыть поток"))?;
    read_limited(&stream, limit).await
}

fn check_size(w: u32, h: u32) -> Result<()> {
    anyhow::ensure!(
        w > 0 && h > 0 && w <= MAX_SIDE && h <= MAX_SIDE
            && u64::from(w) * u64::from(h) * 4 <= MAX_DECODED,
        "слишком большие размеры изображения"
    );
    Ok(())
}

pub fn decode_png(png: &[u8]) -> Result<image::DynamicImage> {
    use image::ImageDecoder;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED);
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(png), image::ImageFormat::Png);
    reader.limits(limits);
    let decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    check_size(w, h)?;
    anyhow::ensure!(decoder.total_bytes() <= MAX_DECODED, "слишком большой объём пикселей");
    Ok(image::DynamicImage::from_decoder(decoder)?)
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
pub async fn read(cb: &gdk::Clipboard, want_images: bool, max_png: usize) -> Result<Option<Captured>> {
    let formats = cb.formats();
    let mimes: Vec<String> = formats.mime_types().iter().map(|m| m.to_string()).collect();
    if mimes.iter().any(|m| SECRET_HINTS.contains(&m.as_str())) {
        return Ok(None);
    }

    // Сначала проверяем действие Thunar, чтобы не заменить вырезание копированием.
    let gnome = "x-special/gnome-copied-files";
    for mime in [gnome, "text/uri-list"] {
        if mimes.iter().any(|m| m == mime)
            && let Ok(b) = read_bytes(cb, mime, MAX_TEXT).await
        {
            let data = decode(&b);
            let uris = parse_uris(&data);
            if !uris.is_empty() {
                let copy = if mime == gnome {
                    data.lines().next() == Some("copy")
                } else {
                    !mimes.iter().any(|m| m == gnome || m == "application/x-kde-cutselection")
                };
                return Ok(Some(Captured::Files { uris, copy }));
            }
        }
    }

    // Текст (если есть и текст, и картинка — например, LibreOffice — это текст)
    let text = if mimes.iter().any(|m| m == "text/plain;charset=utf-8") {
        read_bytes(cb, "text/plain;charset=utf-8", MAX_TEXT).await.ok().map(|b| decode(&b))
    } else if formats.contains_type(glib::Type::STRING) {
        cb.read_text_future().await.ok().flatten()
            .filter(|s| s.len() <= MAX_TEXT).map(|s| s.to_string())
    } else {
        None
    };
    if let Some(text) = text.filter(|s| !s.trim().is_empty()) {
        let mut html = None;
        if mimes.iter().any(|m| m == "text/html")
            && let Ok(b) = read_bytes(cb, "text/html", MAX_HTML).await
        {
            let h = decode(&b);
            if !h.trim().is_empty() {
                html = Some(h);
            }
        }
        return Ok(Some(Captured::Text { text, html }));
    }

    if want_images && mimes.iter().any(|m| m == "image/png") {
        let png = read_bytes(cb, "image/png", max_png).await?;
        return Ok(Some(Captured::Image { png }));
    }
    if want_images && formats.contains_type(gdk::Texture::static_type())
        && let Some(tex) = cb.read_texture_future().await.map_err(|_| anyhow!("ошибка чтения текстуры"))?
    {
        check_size(tex.width() as u32, tex.height() as u32)?;
        let bytes = tex.save_to_png_bytes();
        anyhow::ensure!(bytes.len() <= max_png, "превышен лимит размера");
        return Ok(Some(Captured::Image { png: bytes.to_vec() }));
    }

    // Только HTML без текста
    if mimes.iter().any(|m| m == "text/html")
        && let Ok(b) = read_bytes(cb, "text/html", MAX_HTML).await
    {
        let h = decode(&b);
        let text = fmt::html_to_text(&h);
        if !text.trim().is_empty() {
            return Ok(Some(Captured::Text { text, html: Some(h) }));
        }
    }
    Ok(None)
}

/// Миниатюра и размеры картинки (вызывать в фоновом потоке).
pub fn thumbnail(png: &[u8], max_h: u32) -> Result<(Vec<u8>, i64, i64)> {
    let img = decode_png(png)?;
    let (w, h) = (img.width(), img.height());
    let th = max_h.clamp(64, 600) * 2;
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

/// Один набор данных для групповой вставки и перетаскивания.
pub enum Transfer {
    Files(Vec<String>),
    Text(String),
}

pub fn transfer(
    items: &[crate::store::Item],
    separator: &str,
    text_paths: bool,
    quote_paths: bool,
    mut image_path: impl FnMut(i64) -> Result<String>,
) -> Result<Transfer> {
    use crate::store::{Kind, path_to_uri, uri_to_path};
    let mixed = items.iter().any(|it| it.kind == Kind::Text);
    let files = !mixed && !text_paths && !quote_paths;
    let mut parts = Vec::new();
    for it in items {
        match it.kind {
            Kind::Text => parts.push(it.text.clone()),
            Kind::Image => {
                let path = image_path(it.id)?;
                parts.push(if files {
                    path_to_uri(&path)
                } else if quote_paths {
                    fmt::shell_quote(&path)
                } else {
                    path
                });
            }
            Kind::Files if files => parts.extend(it.uris.iter().cloned()),
            Kind::Files if quote_paths => {
                parts.extend(it.uris.iter().map(|uri| fmt::shell_quote(&uri_to_path(uri))));
            }
            Kind::Files => parts.push(it.text.clone()),
        }
    }
    if files {
        Ok(Transfer::Files(parts))
    } else {
        Ok(Transfer::Text(parts.join(if mixed { separator } else if quote_paths { " " } else { "\n" })))
    }
}

#[test]
fn transfer_preserves_images_and_order() -> Result<()> {
    use crate::store::{Item, Kind};
    let image = Item {
        id: 1, kind: Kind::Image, text: String::new(), html: None, uris: vec![],
        thumb: None, width: 1, height: 1, size: 0, source: String::new(), created: 0,
        pinned: false,
    };
    let second = Item { id: 2, ..image.clone() };
    let path = |id| Ok(format!("/test {id}.png"));
    let images = [image.clone(), second];
    let Transfer::Files(files) = transfer(&images, "\n", false, false, path)? else { panic!() };
    assert_eq!(files, ["file:///test%201.png", "file:///test%202.png"]);
    let Transfer::Text(plain) = transfer(&images, "\n", true, false, path)? else { panic!() };
    assert_eq!(plain, "/test 1.png\n/test 2.png");
    let Transfer::Text(paths) = transfer(&images, "\n", true, true, path)? else { panic!() };
    assert_eq!(paths, "'/test 1.png' '/test 2.png'");
    let text = Item { kind: Kind::Text, text: "Ошибка".into(), ..image.clone() };
    let Transfer::Text(msg) = transfer(&[text, image], "\n", false, false, path)? else { panic!() };
    assert_eq!(msg, "Ошибка\n/test 1.png");
    assert!(transfer(&images, "\n", false, false, |id| {
        if id == 2 { anyhow::bail!("Нет снимка") }
        path(id)
    }).is_err());
    Ok(())
}

#[test]
fn bounded_capture() {
    let context = glib::MainContext::new();
    context.with_thread_default(|| context.block_on(async {
        for size in [65535, 65536, 65537, 1000000] {
            let bytes = glib::Bytes::from_owned(vec![1u8; size]);
            let stream = gio::MemoryInputStream::from_bytes(&bytes);
            let result = read_limited(&stream, 65536).await;
            assert_eq!(stream.tell(), size.min(65537) as i64);
            assert_eq!(result.ok().map(|v| v.len()), (size <= 65536).then_some(size));
        }
    })).unwrap();
    assert!(check_size(8192, 8192).is_err());
    assert!(thumbnail(b"broken", 80).is_err());
    let mut png = std::io::Cursor::new(Vec::new());
    image::GrayImage::new(MAX_SIDE + 1, 1).write_to(&mut png, image::ImageFormat::Png).unwrap();
    assert!(thumbnail(png.get_ref(), 80).is_err());
    assert!(crate::ocr::recognize(png.get_ref(), "eng", &Default::default()).is_err());
}
