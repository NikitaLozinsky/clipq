//! Команды демону через сокет $XDG_RUNTIME_DIR/copyboard.sock: одна строка — одна команда.

use anyhow::Result;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

pub fn socket_path() -> PathBuf {
    dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("copyboard.sock")
}

/// Отправить команду работающему демону. Ошибка — демона нет.
pub fn send(cmd: &str) -> Result<()> {
    let mut s = UnixStream::connect(socket_path())?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.write_all(cmd.as_bytes())?;
    s.write_all(b"\n")?;
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply)?;
    Ok(())
}

/// Слушать сокет; команды приходят в канал (читать в главном потоке GTK).
pub fn listen() -> Result<async_channel::Receiver<String>> {
    let path = socket_path();
    // старый сокет от упавшего демона
    if path.exists() && UnixStream::connect(&path).is_err() {
        let _ = std::fs::remove_file(&path);
    }
    let listener = UnixListener::bind(&path)?;
    let (tx, rx) = async_channel::unbounded();
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let mut line = String::new();
            let mut reader = BufReader::new(&conn);
            if reader.read_line(&mut line).is_ok() {
                let _ = tx.send_blocking(line.trim().to_string());
            }
            let _ = (&conn).write_all(b"ok\n");
        }
    });
    Ok(rx)
}
