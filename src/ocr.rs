//! Текст с картинок: распознавание через Tesseract (готовый открытый движок OCR, LSTM-модели).
//!
//! Модели языков ищутся в ~/.local/share/copyboard/tessdata (туда их можно положить без sudo,
//! например из github.com/tesseract-ocr/tessdata_best), затем в системном /usr/share/tessdata.

use anyhow::{Result, anyhow, bail};
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn user_tessdata() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("copyboard").join("tessdata")
}

const SYSTEM_TESSDATA: &str = "/usr/share/tessdata";

fn has_langs(dir: &Path, langs: &[&str]) -> bool {
    langs.iter().all(|l| dir.join(format!("{l}.traineddata")).is_file())
}

#[derive(Default)]
pub struct Job {
    cancelled: AtomicBool,
    process: Mutex<()>,
}

impl Job {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    fn check(&self, deadline: Instant) -> Result<()> {
        if self.cancelled() {
            bail!("Распознавание отменено");
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "Истекло время распознавания").into());
        }
        Ok(())
    }

    pub fn shutdown(&self) {
        self.cancel();
        // Перед выходом или exec дождаться wait и закрытия каналов.
        drop(self.process.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

/// Распознать текст на PNG. Меньше 60 с ожидания клиента IPC.
pub fn recognize(png: &[u8], langs: &str, job: &Job) -> Result<String> {
    let deadline = Instant::now() + Duration::from_secs(45);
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

    job.check(deadline)?;
    let data = prepare(png)?;
    let mut cmd = Command::new("tesseract");
    // --psm 3 — автоматическая разметка страницы (колонки, абзацы)
    cmd.args(["stdin", "stdout", "-l", langs, "--psm", "3"]);
    if let Some(p) = &prefix {
        cmd.env("TESSDATA_PREFIX", p);
    }
    run(cmd, data, job, deadline)
}

fn run(mut cmd: Command, data: Vec<u8>, job: &Job, deadline: Instant) -> Result<String> {
    let _guard = job.process.lock().unwrap_or_else(|e| e.into_inner());
    job.check(deadline)?;
    let mut child = cmd.process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                anyhow!("не установлен tesseract: sudo pacman -S tesseract")
            } else {
                anyhow!("tesseract: {e}")
            }
        })?;
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    // Одновременно обслуживаем все три канала даже при заполненном stderr.
    let writer = std::thread::spawn(move || stdin.write_all(&data));
    let output = std::thread::spawn(move || std::io::read_to_string(stdout));
    let errors = std::thread::spawn(move || std::io::read_to_string(stderr));
    let status = loop {
        if let Err(e) = job.check(deadline) {
            break Err(e);
        }
        if writer.is_finished() && output.is_finished() && errors.is_finished() {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => {}
                Err(e) => break Err(e.into()),
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let reaped = if status.is_err() {
        // SAFETY: PID ещё не собран и является ID отдельной группы этого запуска.
        if unsafe { libc::killpg(child.id() as i32, libc::SIGKILL) } != 0 {
            let _ = child.kill();
        }
        child.wait().map(|_| ())
    } else {
        Ok(())
    };
    let written = writer.join();
    let stdout = output.join();
    let stderr = errors.join();
    reaped?;
    if !status?.success() {
        let err = stderr.map_err(|_| anyhow!("ошибка чтения stderr"))??;
        bail!("tesseract: {}", err.lines().last().unwrap_or("ошибка"));
    }
    written.map_err(|_| anyhow!("ошибка передачи PNG"))??;
    Ok(tidy(&stdout.map_err(|_| anyhow!("ошибка чтения текста"))??))
}

/// Подготовить картинку: серый цвет, светлый фон (тёмные темы инвертируются),
/// мелкий текст — увеличить вдвое. LSTM-модели Tesseract так ошибаются заметно реже.
fn prepare(png: &[u8]) -> Result<Vec<u8>> {
    let mut gray = crate::clip::decode_png(png)?.into_luma8();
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
    use super::*;

    #[test]
    fn timeout_cancel_and_retry() -> Result<()> {
        for cancel in [false, true] {
            let job = std::sync::Arc::new(Job::default());
            let stop = job.clone();
            let timer = std::thread::spawn(move || {
                if cancel {
                    std::thread::sleep(Duration::from_millis(80));
                    stop.cancel();
                }
            });
            let mut cmd = Command::new("sh");
            cmd.args(["-c", "head -c 131072 /dev/zero >&2; exec sleep 10"]);
            let start = Instant::now();
            let deadline = start + Duration::from_millis(if cancel { 5000 } else { 150 });
            let err = run(cmd, vec![1; 262144], &job, deadline).unwrap_err();
            timer.join().unwrap();
            assert!(start.elapsed() < Duration::from_secs(2));
            if cancel {
                assert!(err.to_string().contains("отменено"));
            } else {
                assert_eq!(err.downcast_ref::<std::io::Error>().unwrap().kind(), std::io::ErrorKind::TimedOut);
            }
        }
        let cmd = Command::new("cat");
        assert_eq!(run(cmd, b"OK".to_vec(), &Job::default(), Instant::now() + Duration::from_secs(2))?, "OK");
        Ok(())
    }

    #[test]
    fn tidy_text() {
        assert_eq!(super::tidy("a  \n\n\n\nb\n\u{c}"), "a\n\nb");
    }
}
