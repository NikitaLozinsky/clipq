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

pub struct Reply(UnixStream, bool, Option<u64>);

impl Reply {
    pub fn request_id(&self) -> Option<u64> {
        self.2
    }

    pub fn finish(mut self, result: Result<(), &'static str>) {
        let sent = if let Some(id) = self.2 {
            let status = match result {
                Ok(()) => "done",
                Err("запись недоступна") => "error unavailable",
                Err("busy" | "Распознавание уже выполняется") => {
                    "error busy"
                }
                Err("истекло время распознавания") => "error timeout",
                Err(_) => "error failed",
            };
            writeln!(self.0, "v1 {id} {status}")
        } else {
            match result {
                Ok(()) => writeln!(self.0, "{}", if self.1 { "done" } else { "ok" }),
                Err(reason) => writeln!(self.0, "error {reason}"),
            }
        };
        if sent.is_err() {
            eprintln!("copyboard: клиент отключился до получения результата");
        }
    }
}

fn receive(mut conn: UnixStream, tx: &async_channel::Sender<Request>) -> Result<()> {
    conn.set_write_timeout(Some(Duration::from_secs(1)))?;
    // Общий срок на всю строку, включая клиентов, присылающих по байту.
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    let mut buf = [0; 8192];
    let mut used = 0;
    let line = loop {
        let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) else {
            return Ok(());
        };
        conn.set_read_timeout(Some(left))?;
        let n = conn.read(&mut buf[used..])?;
        if n == 0 {
            return Ok(());
        }
        if let Some(end) = buf[used..used + n].iter().position(|b| *b == b'\n') {
            break std::str::from_utf8(&buf[..used + end])?;
        }
        used += n;
        if used == buf.len() {
            writeln!(conn, "v1 0 error too_large")?;
            return Ok(());
        }
    };
    if line.starts_with('v') {
        let mut parts = line.splitn(3, ' ');
        let version = parts.next().unwrap();
        let id = parts
            .next()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let command = parts.next().unwrap_or("");
        let valid = match command.split(' ').collect::<Vec<_>>().as_slice() {
            ["ping" | "clear" | "hide"] => true,
            ["ocr", i] => i.parse::<i64>().is_ok(),
            ["copy", i, f] => {
                i.parse::<i64>().is_ok() && crate::fmt::PasteFmt::from_id(f).is_some()
            }
            _ => false,
        };
        if version != "v1" || id == 0 || !valid {
            let code = if version != "v1" {
                "version"
            } else {
                "invalid"
            };
            writeln!(conn, "v1 {id} error {code}")?;
            return Ok(());
        }
        writeln!(conn, "v1 {id} accepted")?;
        let request = Request {
            line: command.into(),
            reply: Some(Reply(conn, true, Some(id))),
        };
        if let Err(e) = tx.try_send(request) {
            e.into_inner().reply.unwrap().finish(Err("busy"));
        }
        return Ok(());
    }
    let verified = line.starts_with("result ");
    let line = line.strip_prefix("result ").unwrap_or(line).to_owned();
    let reply = Reply(conn, verified, None);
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
    fn versioned_results_are_scoped_and_private() -> Result<()> {
        let (tx, rx) = async_channel::bounded(2);
        let request = |line: &str| -> Result<BufReader<UnixStream>> {
            let (mut client, server) = UnixStream::pair()?;
            client.set_read_timeout(Some(Duration::from_secs(1)))?;
            client.write_all(line.as_bytes())?;
            receive(server, &tx)?;
            Ok(BufReader::new(client))
        };
        let response = |mut client: BufReader<UnixStream>| -> Result<String> {
            let mut lines = String::new();
            client.read_to_string(&mut lines)?;
            Ok(lines)
        };
        assert_eq!(response(request("v2 7 clear\n")?)?, "v1 7 error version\n");
        assert_eq!(response(request("v1 0 clear\n")?)?, "v1 0 error invalid\n");
        assert_eq!(
            response(request(&"x".repeat(8192))?)?,
            "v1 0 error too_large\n"
        );
        assert!(rx.is_empty());
        let ocr = request("v1 42 ocr 3\n")?;
        let other = request("v1 43 ping\n")?;
        let first = rx.recv_blocking()?.reply.unwrap();
        rx.recv_blocking()?.reply.unwrap().finish(Ok(()));
        assert_eq!(response(other)?, "v1 43 accepted\nv1 43 done\n");
        first.finish(Err("private diagnostic"));
        assert_eq!(response(ocr)?, "v1 42 accepted\nv1 42 error failed\n");
        Ok(())
    }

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
