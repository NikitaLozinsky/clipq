//! История на диске: SQLite в ~/.local/share/copyboard/history.db.
//!
//! Удаление «мягкое»: строки помечаются номером пакета (`deleted`), чтобы последнее
//! удаление можно было отменить. Старые пакеты стираются при следующем удалении и при запуске.

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text = 0,
    Image = 1,
    Files = 2,
}

impl Kind {
    fn from_i64(v: i64) -> Kind {
        match v {
            1 => Kind::Image,
            2 => Kind::Files,
            _ => Kind::Text,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub kind: Kind,
    /// Текст записи; для файлов — пути по строке.
    pub text: String,
    /// text/html, если программа его дала.
    pub html: Option<String>,
    /// Для файлов — URI (file:///…).
    pub uris: Vec<String>,
    /// Миниатюра PNG для картинок.
    pub thumb: Option<Vec<u8>>,
    pub width: i64,
    pub height: i64,
    /// Размер полной картинки (байт PNG) или текста.
    pub size: i64,
    /// Класс окна, откуда скопировано.
    pub source: String,
    pub created: i64,
    pub pinned: bool,
    /// Текст для поиска в нижнем регистре.
    pub search_key: String,
}

/// Новая запись перед сохранением.
pub enum NewItem {
    Text { text: String, html: Option<String> },
    Image { png: Vec<u8>, thumb: Vec<u8>, width: i64, height: i64 },
    Files { uris: Vec<String> },
}

pub struct Store {
    db: Connection,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn content_hash(kind: Kind, parts: &[&[u8]]) -> i64 {
    let mut h = DefaultHasher::new();
    (kind as i64).hash(&mut h);
    for p in parts {
        p.hash(&mut h);
    }
    h.finish() as i64
}

/// Пути из URI file:///… (с раскодированием %XX).
pub fn uri_to_path(uri: &str) -> String {
    let Some(rest) = uri.strip_prefix("file://") else {
        return uri.to_string();
    };
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&rest[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// URI file:///… из пути (с кодированием спецсимволов).
pub fn path_to_uri(path: &str) -> String {
    if path.contains("://") {
        return path.to_string();
    }
    let mut s = String::from("file://");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

impl Store {
    pub fn path() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("copyboard")
            .join("history.db")
    }

    pub fn open() -> Result<Self> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let db = Connection::open(&path)?;
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 3000;
             CREATE TABLE IF NOT EXISTS items (
                 id      INTEGER PRIMARY KEY,
                 kind    INTEGER NOT NULL,
                 text    TEXT NOT NULL DEFAULT '',
                 html    TEXT,
                 uris    TEXT NOT NULL DEFAULT '',
                 image   BLOB,
                 thumb   BLOB,
                 width   INTEGER NOT NULL DEFAULT 0,
                 height  INTEGER NOT NULL DEFAULT 0,
                 size    INTEGER NOT NULL DEFAULT 0,
                 hash    INTEGER NOT NULL,
                 source  TEXT NOT NULL DEFAULT '',
                 created INTEGER NOT NULL,
                 pinned  INTEGER NOT NULL DEFAULT 0,
                 deleted INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS items_hash ON items(hash);
             CREATE INDEX IF NOT EXISTS items_created ON items(created);",
        )?;
        let store = Self { db };
        store.purge_deleted()?;
        Ok(store)
    }

    /// Добавить запись. Если такая уже есть — поднять её наверх. Возвращает id.
    pub fn add(&self, item: NewItem, source: &str) -> Result<i64> {
        let (kind, hash) = match &item {
            NewItem::Text { text, .. } => (Kind::Text, content_hash(Kind::Text, &[text.as_bytes()])),
            NewItem::Image { png, .. } => (Kind::Image, content_hash(Kind::Image, &[png])),
            NewItem::Files { uris } => {
                (Kind::Files, content_hash(Kind::Files, &[uris.join("\n").as_bytes()]))
            }
        };
        let existing: Option<i64> = self
            .db
            .query_row(
                "SELECT id FROM items WHERE hash = ?1 AND kind = ?2 AND deleted = 0",
                params![hash, kind as i64],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            self.db.execute(
                "UPDATE items SET created = ?1, source = CASE WHEN ?2 = '' THEN source ELSE ?2 END
                 WHERE id = ?3",
                params![now(), source, id],
            )?;
            // HTML мог появиться у того же текста
            if let NewItem::Text { html: Some(html), .. } = &item {
                self.db
                    .execute("UPDATE items SET html = ?1 WHERE id = ?2", params![html, id])?;
            }
            return Ok(id);
        }
        match item {
            NewItem::Text { text, html } => {
                self.db.execute(
                    "INSERT INTO items (kind, text, html, size, hash, source, created)
                     VALUES (0, ?1, ?2, ?3, ?4, ?5, ?6)",
                    params![text, html, text.len() as i64, hash, source, now()],
                )?;
            }
            NewItem::Image { png, thumb, width, height } => {
                self.db.execute(
                    "INSERT INTO items (kind, image, thumb, width, height, size, hash, source, created)
                     VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![png, thumb, width, height, png.len() as i64, hash, source, now()],
                )?;
            }
            NewItem::Files { uris } => {
                let text: Vec<String> = uris.iter().map(|u| uri_to_path(u)).collect();
                self.db.execute(
                    "INSERT INTO items (kind, text, uris, size, hash, source, created)
                     VALUES (2, ?1, ?2, ?3, ?4, ?5, ?6)",
                    params![text.join("\n"), uris.join("\n"), uris.len() as i64, hash, source, now()],
                )?;
            }
        }
        Ok(self.db.last_insert_rowid())
    }

    /// Удалить лишнее сверх лимита (закреплённые не трогаются).
    pub fn trim(&self, max_items: usize) -> Result<()> {
        self.db.execute(
            "DELETE FROM items WHERE pinned = 0 AND deleted = 0 AND id NOT IN (
                 SELECT id FROM items WHERE pinned = 0 AND deleted = 0
                 ORDER BY created DESC LIMIT ?1)",
            params![max_items as i64],
        )?;
        Ok(())
    }

    pub fn list(&self, pinned_on_top: bool) -> Result<Vec<Item>> {
        let order = if pinned_on_top { "pinned DESC, created DESC" } else { "created DESC" };
        let mut st = self.db.prepare(&format!(
            "SELECT id, kind, text, html, uris, thumb, width, height, size, source, created, pinned
             FROM items WHERE deleted = 0 ORDER BY {order}"
        ))?;
        let rows = st.query_map([], |r| {
            let kind = Kind::from_i64(r.get(1)?);
            let text: String = r.get(2)?;
            let uris: String = r.get(4)?;
            let source: String = r.get(9)?;
            let mut key: String = text.chars().take(20_000).collect::<String>().to_lowercase();
            key.push('\n');
            key.push_str(&source.to_lowercase());
            Ok(Item {
                id: r.get(0)?,
                kind,
                text,
                html: r.get(3)?,
                uris: uris.lines().filter(|l| !l.is_empty()).map(String::from).collect(),
                thumb: r.get(5)?,
                width: r.get(6)?,
                height: r.get(7)?,
                size: r.get(8)?,
                source,
                created: r.get(10)?,
                pinned: r.get::<_, i64>(11)? != 0,
                search_key: key,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Полная картинка PNG.
    pub fn image(&self, id: i64) -> Result<Option<Vec<u8>>> {
        Ok(self
            .db
            .query_row("SELECT image FROM items WHERE id = ?1", params![id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    /// Новый текст записи (HTML сбрасывается — он больше не соответствует тексту).
    pub fn set_text(&self, id: i64, text: &str) -> Result<()> {
        let hash = content_hash(Kind::Text, &[text.as_bytes()]);
        self.db.execute(
            "UPDATE items SET text = ?1, html = NULL, size = ?2, hash = ?3 WHERE id = ?4 AND kind = 0",
            params![text, text.len() as i64, hash, id],
        )?;
        Ok(())
    }

    /// Вернуть текст и HTML (отмена правки).
    pub fn restore_text(&self, id: i64, text: &str, html: Option<&str>) -> Result<()> {
        self.set_text(id, text)?;
        self.db.execute("UPDATE items SET html = ?1 WHERE id = ?2", params![html, id])?;
        Ok(())
    }

    /// Новый список файлов (пути по строке).
    pub fn set_files(&self, id: i64, paths: &str) -> Result<()> {
        let uris: Vec<String> = paths
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(path_to_uri)
            .collect();
        let text: Vec<String> = uris.iter().map(|u| uri_to_path(u)).collect();
        let hash = content_hash(Kind::Files, &[uris.join("\n").as_bytes()]);
        self.db.execute(
            "UPDATE items SET text = ?1, uris = ?2, size = ?3, hash = ?4 WHERE id = ?5 AND kind = 2",
            params![text.join("\n"), uris.join("\n"), uris.len() as i64, hash, id],
        )?;
        Ok(())
    }

    pub fn set_pinned(&self, ids: &[i64], pinned: bool) -> Result<()> {
        for id in ids {
            self.db
                .execute("UPDATE items SET pinned = ?1 WHERE id = ?2", params![pinned as i64, id])?;
        }
        Ok(())
    }

    /// Поднять запись наверх (после вставки).
    pub fn touch(&self, id: i64) -> Result<()> {
        self.db.execute("UPDATE items SET created = ?1 WHERE id = ?2", params![now(), id])?;
        Ok(())
    }

    /// Мягко удалить записи. Возвращает номер пакета для отмены (None — нечего удалять).
    pub fn delete(&self, ids: &[i64]) -> Result<Option<i64>> {
        if ids.is_empty() {
            return Ok(None);
        }
        self.purge_deleted()?;
        let batch = now();
        for id in ids {
            self.db
                .execute("UPDATE items SET deleted = ?1 WHERE id = ?2", params![batch, id])?;
        }
        Ok(Some(batch))
    }

    /// Мягко очистить историю. Возвращает (пакет, сколько удалено).
    pub fn clear(&self, with_pinned: bool) -> Result<(Option<i64>, usize)> {
        self.purge_deleted()?;
        let batch = now();
        let n = self.db.execute(
            "UPDATE items SET deleted = ?1 WHERE deleted = 0 AND (?2 OR pinned = 0)",
            params![batch, with_pinned],
        )?;
        Ok(((n > 0).then_some(batch), n))
    }

    pub fn undo(&self, batch: i64) -> Result<usize> {
        Ok(self
            .db
            .execute("UPDATE items SET deleted = 0 WHERE deleted = ?1", params![batch])?)
    }

    pub fn purge_deleted(&self) -> Result<()> {
        self.db.execute("DELETE FROM items WHERE deleted != 0", [])?;
        Ok(())
    }

}
