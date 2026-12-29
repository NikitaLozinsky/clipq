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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Raw,
    Rich,
    Plain,
    Code,
    Png,
    Ocr,
}

pub struct Action {
    pub mode: Mode,
    pub title: &'static str,
    pub hint: &'static str,
    pub quick: bool,
}

impl Mode {
    fn limit(self, max_png: usize) -> usize {
        match self {
            Self::Png | Self::Ocr => max_png,
            Self::Raw | Self::Plain | Self::Rich | Self::Code => 1024 * 1024,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Rich => "rich",
            Self::Plain => "plain",
            Self::Code => "code",
            Self::Png => "png",
            Self::Ocr => "ocr",
        }
    }
}

pub fn available(uris: &[String]) -> &'static [Action] {
    let Some(path) = local_path(uris) else {
        return &[];
    };
    let entries = actions(&path);
    if !entries.is_empty() && Path::new(&path).is_dir() {
        &[]
    } else {
        entries
    }
}

fn actions(path: &str) -> &'static [Action] {
    let path = Path::new(path);
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "md" | "markdown" | "mdown" => &[
            Action {
                mode: Mode::Raw,
                title: "Исходник",
                hint: "Вставить Markdown с разметкой",
                quick: true,
            },
            Action {
                mode: Mode::Rich,
                title: "С оформлением",
                hint: "Вставить как HTML или текст без разметки",
                quick: true,
            },
            Action {
                mode: Mode::Plain,
                title: "Без разметки",
                hint: "Вставить текст без разметки Markdown",
                quick: false,
            },
        ],
        "png" => &[
            Action {
                mode: Mode::Png,
                title: "Картинка",
                hint: "Вставить PNG. В терминале с отключённой передачей картинок — путь к исходному файлу",
                quick: true,
            },
            Action {
                mode: Mode::Ocr,
                title: "Текст",
                hint: "Распознать и вставить текст из PNG",
                quick: true,
            },
        ],
        "txt" | "log" | "csv" | "tsv" | "json" | "jsonl" | "toml" | "ini" | "conf" | "cfg"
        | "yaml" | "yml" | "xml" | "html" | "css" | "rs" | "py" | "js" | "ts" | "jsx" | "tsx"
        | "java" | "kt" | "kts" | "go" | "c" | "h" | "cpp" | "hpp" | "cs" | "sql" | "bsl"
        | "os" | "sh" | "bash" | "fish" | "zsh" | "diff" | "patch" => &[
            Action {
                mode: Mode::Raw,
                title: "Текст",
                hint: "Вставить содержимое файла как текст",
                quick: true,
            },
            Action {
                mode: Mode::Code,
                title: "Блок кода",
                hint: "Вставить содержимое в блоке кода Markdown",
                quick: true,
            },
        ],
        _ => &[],
    }
}

pub fn read(
    path: &str,
    action: Mode,
    max_png: usize,
    langs: &str,
    job: Option<&ocr::Job>,
) -> Result<Content> {
    ensure!(
        actions(path).iter().any(|a| a.mode == action),
        "Неподходящий формат"
    );
    let limit = action.limit(max_png);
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
    if matches!(action, Mode::Png | Mode::Ocr) {
        if action == Mode::Png {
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
        Mode::Rich => fmt::PasteFmt::MdRich,
        Mode::Plain => fmt::PasteFmt::MdStrip,
        Mode::Code => {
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
        Mode::Raw => fmt::PasteFmt::MdRaw,
        Mode::Png | Mode::Ocr => unreachable!(),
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
    fn registry() {
        use Mode::*;
        for (path, menu, quick) in [
            ("file:///notes.md", vec![Raw, Rich, Plain], vec![Raw, Rich]),
            ("file:///screen.PNG", vec![Png, Ocr], vec![Png, Ocr]),
            ("file:///module.bsl", vec![Raw, Code], vec![Raw, Code]),
        ] {
            let list = available(&[path.into()]);
            assert_eq!(list.iter().map(|a| a.mode).collect::<Vec<_>>(), menu);
            assert_eq!(
                list.iter()
                    .filter(|a| a.quick)
                    .map(|a| a.mode)
                    .collect::<Vec<_>>(),
                quick
            );
            for a in list {
                assert_eq!(
                    list.iter().filter(|b| b.mode.id() == a.mode.id()).count(),
                    1
                );
            }
        }
        assert!(available(&["file:///a.md".into(), "file:///b.md".into()]).is_empty());
    }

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
        assert!(text(&md, Mode::Raw).is_err());
        let source = "# Заголовок\n\n**Текст**\n";
        fs::write(&md, source)?;
        assert_eq!(text(&md, Mode::Raw)?.text, source);
        let rich = text(&md, Mode::Rich)?;
        assert!(rich.html.unwrap().contains("<strong>Текст</strong>"));
        let plain = text(&md, Mode::Plain)?;
        assert!(plain.html.is_none());
        assert_eq!(plain.text, rich.text);
        fs::write(&code, "// ```\n")?;
        assert_eq!(text(&code, Mode::Code)?.text, "````rust\n// ```\n````");
        assert!(text(&code, Mode::Rich).is_err());
        for bytes in [vec![], vec![0xff], vec![0], vec![b'a'; 1024 * 1024 + 1]] {
            fs::write(&md, bytes)?;
            assert!(text(&md, Mode::Raw).is_err());
        }
        fs::remove_file(&md)?;
        std::os::unix::fs::symlink(&code, &md)?;
        assert!(text(&md, Mode::Raw).is_err());
        fs::remove_file(&md)?;
        fs::create_dir(&md)?;
        assert!(text(&md, Mode::Raw).is_err());
        assert!(available(&[store::path_to_uri(md.to_str().unwrap())]).is_empty());
        fs::remove_dir(&md)?;
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&md)
                .status()?
                .success()
        );
        assert!(text(&md, Mode::Raw).is_err());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
