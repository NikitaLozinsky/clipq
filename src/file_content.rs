//! Действия по явному запросу пользователя. В истории остаются только URI.
use crate::{clip, fmt, ocr, store};
use anyhow::{Context, Result, ensure};
use std::{fs::File, io::Read, os::unix::fs::OpenOptionsExt, path::Path};

pub enum Content {
    Text(fmt::TextOut),
    Png(Vec<u8>),
}

pub fn local_path(uris: &[String]) -> Option<String> {
    let [uri] = uris else { return None };
    uri.starts_with("file:///").then(|| store::uri_to_path(uri))
}

// Идентификатор действия, короткая подпись, пункт меню и подсказка.
pub fn actions(path: &str) -> &'static [(&'static str, &'static str, &'static str)] {
    let path = Path::new(path);
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "md" | "markdown" | "mdown" => &[
            ("raw", "Исходник", "Вставить Markdown с разметкой"),
            (
                "rich",
                "С оформлением",
                "Вставить как HTML или текст без разметки",
            ),
            (
                "plain",
                "Без разметки",
                "Вставить текст без разметки Markdown",
            ),
        ],
        "png" => &[
            ("png", "Картинка", "Вставить PNG. В терминале с отключённой передачей картинок — путь к исходному файлу"),
            ("ocr", "Текст", "Распознать и вставить текст из PNG"),
        ],
        "txt" | "log" | "csv" | "tsv" | "json" | "jsonl" | "toml" | "ini" | "conf" | "cfg"
        | "yaml" | "yml" | "xml" | "html" | "css" | "rs" | "py" | "js" | "ts" | "jsx" | "tsx"
        | "java" | "kt" | "kts" | "go" | "c" | "h" | "cpp" | "hpp" | "cs" | "sql" | "bsl"
        | "os" | "sh" | "bash" | "fish" | "zsh" | "diff" | "patch" => &[
            ("raw", "Текст", "Вставить содержимое файла как текст"),
            (
                "code",
                "Блок кода",
                "Вставить содержимое в блоке кода Markdown",
            ),
        ],
        _ => &[],
    }
}

pub fn read(path: &str, action: &str, max_png: usize, langs: &str, job: Option<&ocr::Job>) -> Result<Content> {
    ensure!(
        actions(path).iter().any(|a| a.0 == action),
        "Неподходящий формат"
    );
    let image = matches!(action, "png" | "ocr");
    let limit = if image { max_png } else { 1024 * 1024 };
    let path = Path::new(path);
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .context("Файл недоступен или является символьной ссылкой")?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "Нужен обычный файл");
    ensure!(
        meta.len() <= limit as u64,
        "Файл больше лимита {} МиБ",
        limit / 1024 / 1024
    );
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .context("Ошибка чтения файла")?;
    ensure!(
        bytes.len() <= limit,
        "Файл больше лимита {} МиБ",
        limit / 1024 / 1024
    );
    ensure!(!bytes.is_empty(), "Файл пуст");
    if image {
        if action == "png" {
            clip::decode_png(&bytes).context("Повреждённый или слишком большой PNG")?;
            return Ok(Content::Png(bytes));
        }
        let text = ocr::recognize(&bytes, langs, job.context("Нет задания OCR")?)?;
        ensure!(!text.trim().is_empty(), "Текст не найден");
        return Ok(Content::Text(fmt::TextOut { text, html: None }));
    }
    let text = std::str::from_utf8(&bytes).context("Нужен текст в UTF-8")?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    ensure!(
        !text.is_empty() && !text.contains('\0'),
        "Пустой или двоичный файл"
    );
    let format = match action {
        "rich" => fmt::PasteFmt::MdRich,
        "plain" => fmt::PasteFmt::MdStrip,
        "code" => {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let language = match ext.as_str() {
                "rs" => "rust",
                "py" => "python",
                "js" => "javascript",
                "ts" => "typescript",
                "yml" => "yaml",
                "txt" | "log" => "text",
                other => other,
            };
            return Ok(Content::Text(fmt::TextOut {
                text: fmt::code_block(text, language),
                html: None,
            }));
        }
        _ => fmt::PasteFmt::MdRaw,
    };
    let out = fmt::text_for_paste(text, None, format);
    ensure!(
        !out.text.is_empty() || out.html.is_some(),
        "Нет текста для вставки"
    );
    Ok(Content::Text(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn file_formats() -> Result<()> {
        assert_eq!(
            local_path(&["file:///tmp/a%20b.md".into()]).as_deref(),
            Some("/tmp/a b.md")
        );
        assert!(local_path(&["file:///a".into(), "file:///b".into()]).is_none());
        assert!(local_path(&["file://host/test.md".into()]).is_none());
        assert!(actions("archive.zip").is_empty());
        let dir = std::env::temp_dir().join(format!(
            "copyboard-file-{}-{}",
            std::process::id(),
            store::now()
        ));
        fs::create_dir(&dir)?;
        let md = dir.join("test.MD");
        let code = dir.join("test.rs");
        let text = |path: &Path, action| -> Result<fmt::TextOut> {
            let Content::Text(out) = read(path.to_str().unwrap(), action, 1024, "", None)? else {
                panic!()
            };
            Ok(out)
        };
        assert!(text(&md, "raw").is_err());
        let source = "# Заголовок\n\n**Текст**\n";
        fs::write(&md, source)?;
        assert_eq!(text(&md, "raw")?.text, source);
        let rich = text(&md, "rich")?;
        assert!(rich.html.unwrap().contains("<strong>Текст</strong>"));
        let plain = text(&md, "plain")?;
        assert!(plain.html.is_none());
        assert_eq!(plain.text, rich.text);
        fs::write(&code, "// ```\n")?;
        assert_eq!(text(&code, "code")?.text, "````rust\n// ```\n````");
        assert!(text(&code, "rich").is_err());
        for bytes in [vec![], vec![0xff], vec![0], vec![b'a'; 1024 * 1024 + 1]] {
            fs::write(&md, bytes)?;
            assert!(text(&md, "raw").is_err());
        }
        fs::remove_file(&md)?;
        std::os::unix::fs::symlink(&code, &md)?;
        assert!(text(&md, "raw").is_err());
        fs::remove_file(&md)?;
        fs::create_dir(&md)?;
        assert!(text(&md, "raw").is_err());
        fs::remove_dir(&md)?;
        assert!(std::process::Command::new("mkfifo").arg(&md).status()?.success());
        assert!(text(&md, "raw").is_err());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
