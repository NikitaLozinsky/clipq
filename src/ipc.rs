//! Команды демону через сокет $XDG_RUNTIME_DIR/copyboard.sock: одна строка — одна команда.

use anyhow::{Context, Result, bail};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

pub fn socket_path() -> PathBuf {
    dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("copyboard.sock")
}

/// Только отсутствие слушателя до отправки допускает автономную очистку.
pub fn execute(cmd: &str) -> Result<()> {
    let stream = match UnixStream::connect(socket_path()) {
        Ok(s) => s,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
            if cmd == "clear" {
                return crate::store::Store::open()?.clear_permanently();
            }
            bail!("демон не запущен");
        }
        Err(e) => return Err(e).context("ошибка подключения к демону"),
    };
    exchange(stream, cmd, true)
}

/// Показ окна и ping сохраняют короткое подтверждение до возможного exec.
pub fn send(cmd: &str) -> Result<()> {
    exchange(UnixStream::connect(socket_path())?, cmd, false)
}

fn exchange(mut s: UnixStream, cmd: &str, result: bool) -> Result<()> {
    let timeout = if cmd.starts_with("ocr ") { 60 } else { 3 };
    s.set_read_timeout(Some(Duration::from_secs(timeout)))?;
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    // Старый демон игнорирует незнакомую команду и отвечает только ok.
    writeln!(s, "{}{cmd}", if result { "result " } else { "" })?;
    let mut reply = String::new();
    match BufReader::new(s).take(1024).read_line(&mut reply) {
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
            bail!("тайм-аут ответа демона, результат неизвестен");
        }
        other => {
            other.context("ошибка чтения ответа демона")?;
        }
    }
    match reply.strip_suffix('\n') {
        Some("done") if result => Ok(()),
        Some("ok") if !result => Ok(()),
        Some("ok") => {
            bail!("старый демон не подтвердил выполнение, обновите его через copyboard show")
        }
        Some(line) if line.starts_with("error ") => bail!("команда отклонена: {}", &line[6..]),
        _ => bail!("нет корректного ответа демона, результат неизвестен"),
    }
}

pub struct Request {
    pub line: String,
    pub reply: Option<Reply>,
}

pub struct Reply(UnixStream, bool);

impl Reply {
    pub fn finish(mut self, result: Result<(), &'static str>) {
        let sent = match result {
            Ok(()) => writeln!(self.0, "{}", if self.1 { "done" } else { "ok" }),
            Err(reason) => writeln!(self.0, "error {reason}"),
        };
        if sent.is_err() {
            eprintln!("copyboard: клиент отключился до получения результата");
        }
    }
}

fn receive(conn: UnixStream, tx: &async_channel::Sender<Request>) -> Result<()> {
    conn.set_read_timeout(Some(Duration::from_secs(3)))?;
    conn.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut line = String::new();
    BufReader::new(&conn).take(8192).read_line(&mut line)?;
    let Some(line) = line.strip_suffix('\n') else {
        return Ok(());
    };
    let verified = line.starts_with("result ");
    let line = line.strip_prefix("result ").unwrap_or(line).to_owned();
    let reply = Reply(conn, verified);
    // Старый клиент при тайм-ауте clear сам удаляет строки из БД.
    // Только для его старого протокола оставляем подтверждение постановки в очередь.
    if !verified
        && matches!(
            line.split_whitespace().next(),
            Some("ping" | "show" | "toggle" | "settings" | "clear")
        )
    {
        reply.finish(Ok(()));
        tx.send_blocking(Request { line, reply: None })?;
    } else {
        tx.send_blocking(Request {
            line,
            reply: Some(reply),
        })?;
    }
    Ok(())
}

pub fn listen() -> Result<async_channel::Receiver<Request>> {
    let path = socket_path();
    if path.exists()
        && UnixStream::connect(&path).is_err_and(|e| e.kind() == ErrorKind::ConnectionRefused)
    {
        std::fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    let (tx, rx) = async_channel::bounded(64);
    // Долгий OCR не занимает поток чтения. Неполная строка не блокирует весь сокет.
    let listener = std::sync::Arc::new(listener);
    for _ in 0..4 {
        let listener = listener.clone();
        let tx = tx.clone();
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                if let Err(err) = receive(conn, &tx) {
                    eprintln!("copyboard: ошибка приёма команды: {err}");
                }
            }
        });
    }
    Ok(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmed_commands_require_complete_result() -> Result<()> {
        for response in ["", "done", "ok\n", "error failed\n", "done\n"] {
            let (client, mut server) = UnixStream::pair()?;
            let worker = std::thread::spawn(move || exchange(client, "clear", true));
            let mut line = String::new();
            BufReader::new(&server).read_line(&mut line)?;
            assert_eq!(line, "result clear\n");
            server.write_all(response.as_bytes())?;
            drop(server);
            assert_eq!(worker.join().unwrap().is_ok(), response == "done\n");
        }
        Ok(())
    }

    #[test]
    fn pending_ocr_does_not_block_other_requests() -> Result<()> {
        let (tx, rx) = async_channel::bounded(2);
        let (client, server) = UnixStream::pair()?;
        let ocr = std::thread::spawn(move || exchange(client, "ocr 1", true));
        receive(server, &tx)?;
        let first = rx.recv_blocking()?;
        assert_eq!(first.line, "ocr 1");
        let (client, server) = UnixStream::pair()?;
        let copy = std::thread::spawn(move || exchange(client, "copy 2 original", true));
        receive(server, &tx)?;
        rx.recv_blocking()?
            .reply
            .unwrap()
            .finish(Err("запись недоступна"));
        assert!(
            copy.join()
                .unwrap()
                .unwrap_err()
                .to_string()
                .contains("запись недоступна")
        );
        assert!(!ocr.is_finished());
        first.reply.unwrap().finish(Ok(()));
        ocr.join().unwrap()
    }
}
