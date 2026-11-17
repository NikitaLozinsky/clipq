//! Текст с картинок: распознавание через Tesseract (готовый открытый движок OCR, LSTM-модели).
//!
//! Модели языков ищутся в ~/.local/share/copyboard/tessdata (туда их можно положить без sudo,
//! например из github.com/tesseract-ocr/tessdata_best), затем в системном /usr/share/tessdata.

use anyhow::{Result, anyhow, bail};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn user_tessdata() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("copyboard").join("tessdata")
}

const SYSTEM_TESSDATA: &str = "/usr/share/tessdata";

fn has_langs(dir: &Path, langs: &[&str]) -> bool {
    langs.iter().all(|l| dir.join(format!("{l}.traineddata")).is_file())
}

/// Распознать текст на PNG. `langs` — как у tesseract: «rus+eng».
pub fn recognize(png: &[u8], langs: &str) -> Result<String> {
    let list: Vec<&str> = langs.split('+').map(str::trim).filter(|l| !l.is_empty()).collect();
    if list.is_empty() {
        bail!("не заданы языки распознавания");
    }
    let user = user_tessdata();
    let prefix = if has_langs(&user, &list) {
        Some(user)
    } else if has_langs(Path::new(SYSTEM_TESSDATA), &list) {
        None
    } else {
        bail!(
            "нет моделей языков {langs}: sudo pacman -S {} или положите *.traineddata в {}",
            list.iter().map(|l| format!("tesseract-data-{l}")).collect::<Vec<_>>().join(" "),
            user.display()
        );
    };

    let mut cmd = Command::new("tesseract");
    // --psm 3 — автоматическая разметка страницы (колонки, абзацы)
    cmd.args(["stdin", "stdout", "-l", langs, "--psm", "3"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(p) = &prefix {
        cmd.env("TESSDATA_PREFIX", p);
    }
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow!("не установлен tesseract: sudo pacman -S tesseract")
        } else {
            anyhow!("tesseract: {e}")
        }
    })?;
    // пишем из отдельного потока, чтобы большой PNG не упёрся в заполненный stdout
    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("tesseract: нет stdin"))?;
    let data = prepare(png).unwrap_or_else(|_| png.to_vec());
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let out = child.wait_with_output()?;
    let _ = writer.join();
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("tesseract: {}", err.lines().last().unwrap_or("ошибка"));
    }
    Ok(tidy(&String::from_utf8_lossy(&out.stdout)))
}

/// Подготовить картинку: серый цвет, светлый фон (тёмные темы инвертируются),
/// мелкий текст — увеличить вдвое. LSTM-модели Tesseract так ошибаются заметно реже.
fn prepare(png: &[u8]) -> Result<Vec<u8>> {
    let img = image::load_from_memory(png)?;
    let mut gray = img.to_luma8();
    let n = gray.pixels().len().max(1) as u64;
    let mean = gray.pixels().map(|p| p.0[0] as u64).sum::<u64>() / n;
    if mean < 128 {
        image::imageops::invert(&mut gray);
    }
    let (w, h) = gray.dimensions();
    let gray = if h < 1600 && w < 2600 {
        image::imageops::resize(&gray, w * 2, h * 2, image::imageops::FilterType::CatmullRom)
    } else {
        gray
    };
    let mut out = std::io::Cursor::new(Vec::new());
    gray.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// Убрать хвостовые пробелы, лишние пустые строки и символ конца страницы.
fn tidy(s: &str) -> String {
    let mut out = String::new();
    let mut blank = 0;
    for line in s.replace('\u{c}', "").lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn tidy_text() {
        assert_eq!(super::tidy("a  \n\n\n\nb\n\u{c}"), "a\n\nb");
    }
}
