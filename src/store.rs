//! История на диске: SQLite в ~/.local/share/copyboard/history.db.
//!
//! Удаление «мягкое»: строки помечаются номером пакета (`deleted`), чтобы последнее
//! удаление можно было отменить. Старые пакеты стираются при следующем удалении и при запуске демона.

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
        Self::open_at(path)
    }

    pub(crate) fn open_at(path: PathBuf) -> Result<Self> {
        let db = Connection::open(path)?;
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
        Ok(Self { db })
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
            .query_row("SELECT image FROM items WHERE id = ?1 AND deleted = 0", params![id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    pub fn set_text(&self, id: i64, text: &str, html: Option<&str>) -> Result<()> {
        let hash = content_hash(Kind::Text, &[text.as_bytes()]);
        let n = self.db.execute(
            "UPDATE items SET text = ?1, html = ?2, size = ?3, hash = ?4
             WHERE id = ?5 AND kind = 0 AND deleted = 0",
            params![text, html, text.len() as i64, hash, id],
        )?;
        anyhow::ensure!(n == 1, "Запись недоступна");
        Ok(())
    }

    pub fn edit_texts(&self, edits: &[(i64, String, Option<String>)]) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        for (id, text, html) in edits {
            self.set_text(*id, text, html.as_deref())?;
        }
        tx.commit()?;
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
        let n = self.db.execute(
            "UPDATE items SET text = ?1, uris = ?2, size = ?3, hash = ?4 WHERE id = ?5 AND kind = 2 AND deleted = 0",
            params![text.join("\n"), uris.join("\n"), uris.len() as i64, hash, id],
        )?;
        anyhow::ensure!(n == 1, "Запись недоступна");
        Ok(())
    }

    pub fn set_pinned(&self, ids: &[i64], pinned: bool) -> Result<usize> {
        let tx = self.db.unchecked_transaction()?;
        let mut n = 0;
        for id in ids {
            n += tx.execute(
                "UPDATE items SET pinned = ?1 WHERE id = ?2 AND deleted = 0 AND pinned != ?1",
                params![pinned, id],
            )?;
        }
        tx.commit()?;
        Ok(n)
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
        let tx = self.db.unchecked_transaction()?;
        self.purge_deleted()?;
        let batch = now();
        for id in ids {
            let n = tx.execute(
                "UPDATE items SET deleted = ?1 WHERE id = ?2 AND deleted = 0 AND pinned = 0",
                params![batch, id],
            )?;
            anyhow::ensure!(n == 1, "Запись недоступна");
        }
        tx.commit()?;
        Ok(Some(batch))
    }

    /// Мягко очистить историю. Возвращает (пакет, сколько удалено).
    pub fn clear(&self) -> Result<(Option<i64>, usize)> {
        let tx = self.db.unchecked_transaction()?;
        self.purge_deleted()?;
        let batch = now();
        let n = self.db.execute(
            "UPDATE items SET deleted = ?1 WHERE deleted = 0 AND pinned = 0",
            [batch],
        )?;
        if n == 0 {
            return Ok((None, 0));
        }
        tx.commit()?;
        Ok((Some(batch), n))
    }

    pub fn clear_permanently(&self) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute("DELETE FROM items WHERE pinned = 0", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn undo(&self, batch: i64) -> Result<usize> {
        let tx = self.db.unchecked_transaction()?;
        let n = tx.execute("UPDATE items SET deleted = 0 WHERE deleted = ?1", [batch])?;
        tx.commit()?;
        Ok(n)
    }

    pub fn purge_deleted(&self) -> Result<()> {
        self.db.execute("DELETE FROM items WHERE deleted != 0", [])?;
        Ok(())
    }

}

#[test]
fn list_preserves_undo() -> Result<()> {
    let path = "file:list_preserves_undo?mode=memory&cache=shared";
    let store = Store::open_at(path.into())?;
    let item = NewItem::Text { text: "пример".into(), html: None };
    let id = store.add(item, "test")?;
    let pinned = store.add(NewItem::Text { text: "важное".into(), html: None }, "")?;
    store.set_pinned(&[pinned], true)?;
    let batch = store.delete(&[id])?.unwrap();

    let reader = Store::open_at(path.into())?;
    assert_eq!(reader.list(false)?.len(), 1);
    assert_eq!(store.undo(batch)?, 1);
    let items = store.list(true)?;
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, pinned);
    assert!(items[0].pinned);
    assert_eq!(items[1].id, id);
    assert_eq!(items[1].text, "пример");
    Ok(())
}

#[test]
fn batches_roll_back_on_second_row() -> Result<()> {
    let store = Store::open_at(":memory:".into())?;
    let db = &store.db;
    let old = [(1, String::from("a"), Some(String::from("<b>a</b>"))), (2, "b".into(), None)];
    for (_, text, html) in &old {
        store.add(NewItem::Text { text: text.clone(), html: html.clone() }, "")?;
    }
    let third = store.add(NewItem::Text { text: "c".into(), html: None }, "")?;
    let batch = store.delete(&[third])?.unwrap();
    let snapshot = || -> rusqlite::Result<String> {
        db.query_row(
            "SELECT json_group_array(json_array(id,text,html,hash,size,pinned,deleted) ORDER BY id)
             FROM items", [], |row| row.get(0),
        )
    };
    let fail = "CREATE TRIGGER fail BEFORE UPDATE ON items WHEN OLD.id = 2
                BEGIN SELECT RAISE(FAIL, 'second row'); END;";
    let new = [(1, "first".into(), None), (2, "second".into(), None)];
    let before = snapshot()?;
    db.execute_batch(fail)?;
    assert!(store.delete(&[1, 2]).is_err());
    assert_eq!(snapshot()?, before);
    assert!(store.clear().is_err());
    assert_eq!(snapshot()?, before);
    assert!(store.set_pinned(&[1, 2], true).is_err());
    assert_eq!(snapshot()?, before);
    assert!(store.edit_texts(&new).is_err());
    assert_eq!(snapshot()?, before);
    db.execute_batch("DROP TRIGGER fail")?;
    store.edit_texts(&new)?;
    let edited = snapshot()?;
    db.execute_batch(fail)?;
    assert!(store.edit_texts(&old).is_err());
    assert_eq!(snapshot()?, edited);
    db.execute_batch("DROP TRIGGER fail")?;
    store.edit_texts(&old)?;
    assert_eq!(snapshot()?, before);
    assert_eq!(store.delete(&[])?, None);
    store.set_pinned(&[1, 2], true)?;
    assert_eq!(store.clear()?, (None, 0));
    assert_eq!(store.undo(batch)?, 1);
    store.set_pinned(&[1, 2], false)?;
    let batch = store.delete(&[1, 2])?.unwrap();
    let deleted = snapshot()?;
    db.execute_batch(fail)?;
    assert!(store.undo(batch).is_err());
    assert_eq!(snapshot()?, deleted);
    db.execute_batch("DROP TRIGGER fail")?;
    assert_eq!(store.undo(batch)?, 2);
    let before = snapshot()?;
    db.execute_batch(&fail.replace("BEFORE UPDATE", "BEFORE DELETE"))?;
    assert!(store.clear_permanently().is_err());
    assert_eq!(snapshot()?, before);
    Ok(())
}

#[test]
fn pinned_items_require_unpinning_before_delete() -> Result<()> {
    let store = Store::open_at(":memory:".into())?;
    let id = store.add(NewItem::Text { text: "важное".into(), html: None }, "")?;
    store.set_pinned(&[id], true)?;
    assert!(store.delete(&[id]).is_err());
    assert_eq!(store.clear()?, (None, 0));
    store.clear_permanently()?;
    assert_eq!(store.list(false)?[0].id, id);
    store.set_pinned(&[id], false)?;
    assert!(store.delete(&[id])?.is_some());
    assert!(store.list(false)?.is_empty());
    Ok(())
}
