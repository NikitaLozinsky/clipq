//! История на диске: SQLite в ~/.local/share/copyboard/history.db.
//!
//! Удаление «мягкое»: строки помечаются номером пакета (`deleted`), чтобы последнее
//! удаление можно было отменить. Старые пакеты стираются при следующем удалении и при запуске демона.

mod limits;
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

pub struct Entry {
    pub id: i64,
    pub kind: Kind,
    pub pinned: bool,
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
}

/// Слова запроса — буквальные подстроки, в том числе внутри слов и путей.
#[derive(Default)]
pub struct Search(Vec<Result<regex::Regex, String>>);

impl Search {
    pub fn new(query: &str) -> Self {
        Self(query.split_whitespace().map(|word| {
            regex::RegexBuilder::new(&regex::escape(word))
                .case_insensitive(true)
                .build()
                .map_err(|_| word.to_lowercase())
        }).collect())
    }

    #[cfg(test)]
    pub fn matches(&self, item: &Item) -> bool {
        self.contains(&item.text, &item.source)
    }

    fn contains(&self, text: &str, source: &str) -> bool {
        self.0.iter().all(|term| match term {
            Ok(re) => re.is_match(source) || re.is_match(text),
            // Очень длинное слово может превысить лимит компилятора regex.
            Err(word) => source.to_lowercase().contains(word) || text.to_lowercase().contains(word),
        })
    }
}

/// Новая запись перед сохранением.
pub enum NewItem {
    Text { text: String, html: Option<String> },
    Image { png: Vec<u8>, thumb: Vec<u8>, width: i64, height: i64 },
    Files { uris: Vec<String> },
}

pub struct Summary {
    pub id: i64,
    pub pinned: bool,
    pub preview: String,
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
            && let Ok(v) = u8::from_str_radix(rest.get(i + 1..i + 3).unwrap_or(""), 16)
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

    pub fn reader() -> Result<Self> {
        let db = Connection::open_with_flags(Self::path(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Self { db })
    }

    pub fn open() -> Result<Self> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::open_at(path)
    }

    pub(crate) fn open_at(path: PathBuf) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA busy_timeout = 3000;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )?;
        Self::migrate(&mut db)?;
        Ok(Self { db })
    }

    const SCHEMA: &str = "CREATE TABLE items (
                 id      INTEGER PRIMARY KEY AUTOINCREMENT,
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
             );";

    fn migrate(db: &mut Connection) -> Result<()> {
        let version = |c: &Connection| c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
        if version(db)? == 1 {
            return Ok(());
        }
        // Второй клиент мог завершить перенос, пока мы ждали блокировку.
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        match version(&tx)? {
            1 => return Ok(()),
            0 => {}
            v => anyhow::bail!("Неизвестная версия базы истории: {v}"),
        }
        let legacy = tx.table_exists(None, "items")?;
        if legacy {
            tx.execute_batch("ALTER TABLE items RENAME TO items_v0")?;
        }
        tx.execute_batch(Self::SCHEMA)?;
        if legacy {
            tx.execute_batch(
                "INSERT INTO items SELECT id, kind, text, html, uris, image, thumb, width, height,
                 size, hash, source, created, pinned, deleted FROM items_v0;
                 DROP TABLE items_v0;",
            )?;
        }
        tx.execute_batch(
            "CREATE INDEX items_hash ON items(hash);
             CREATE INDEX items_created ON items(created);
             PRAGMA user_version = 1;",
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Добавить запись. Если такая уже есть — поднять её наверх. Возвращает id.
    fn add(&self, item: NewItem, source: &str) -> Result<i64> {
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
            let html = match &item {
                NewItem::Text { html, .. } => html.as_deref(),
                _ => None,
            };
            self.db.execute(
                "UPDATE items SET created = ?1, source = CASE WHEN ?2 = '' THEN source ELSE ?2 END,
                 html = ?3 WHERE id = ?4",
                params![now(), source, html, id],
            )?;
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

    pub fn summaries(&self, limit: usize) -> Result<Vec<Summary>> {
        let mut st = self.db.prepare(
            "SELECT id, pinned, kind, text, width, height FROM items
             WHERE deleted = 0 ORDER BY pinned DESC, created DESC, id ASC LIMIT ?1",
        )?;
        let rows = st.query_map([i64::try_from(limit)?], |r| {
            let preview = match Kind::from_i64(r.get(2)?) {
                Kind::Image => format!("[картинка {}×{}]", r.get::<_, i64>(4)?, r.get::<_, i64>(5)?),
                _ => crate::fmt::one_line(r.get_ref(3)?.as_str()?).chars().take(100).collect(),
            };
            Ok(Summary { id: r.get(0)?, pinned: r.get(1)?, preview })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn index(&self, pinned: bool) -> Result<Vec<Entry>> {
        let mut st = self.db.prepare_cached(
            "SELECT id,kind,pinned FROM items WHERE deleted=0
             ORDER BY CASE WHEN ?1 THEN pinned ELSE 0 END DESC, created DESC, id DESC")?;
        let rows = st.query_map([pinned], |r| Ok(Entry {
            id: r.get(0)?, kind: Kind::from_i64(r.get(1)?), pinned: r.get(2)?,
        }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn matches(&self, query: &Search) -> Result<Option<std::collections::HashSet<i64>>> {
        if query.0.is_empty() { return Ok(None); }
        let mut st = self.db.prepare_cached("SELECT id,text,source FROM items WHERE deleted=0")?;
        let mut rows = st.query([])?;
        let mut ids = std::collections::HashSet::new();
        while let Some(r) = rows.next()? {
            if query.contains(r.get_ref(1)?.as_str()?, r.get_ref(2)?.as_str()?) {
                ids.insert(r.get(0)?);
            }
        }
        Ok(Some(ids))
    }

    #[cfg(test)]
    pub fn list(&self, pinned_on_top: bool) -> Result<Vec<Item>> {
        self.select(pinned_on_top, None)
    }

    pub fn get(&self, id: i64) -> Result<Option<Item>> {
        Ok(self.select(false, Some(id))?.pop())
    }

    fn select(&self, pinned_on_top: bool, id: Option<i64>) -> Result<Vec<Item>> {
        let filter = if id.is_some() { " AND id = ?1" } else { "" };
        let order = if pinned_on_top { "pinned DESC, created DESC" } else { "created DESC" };
        let mut st = self.db.prepare_cached(&format!(
            "SELECT id, kind, text, html, uris, thumb, width, height, size, source, created, pinned
             FROM items WHERE deleted = 0{filter} ORDER BY {order}"
        ))?;
        let rows = st.query_map(rusqlite::params_from_iter(id), |r| {
            let kind = Kind::from_i64(r.get(1)?);
            let text: String = r.get(2)?;
            let uris: String = r.get(4)?;
            let source: String = r.get(9)?;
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
    pub fn clear(&self, request: Option<u64>) -> Result<(Option<i64>, usize)> {
        let tx = self.db.unchecked_transaction()?;
        // Маркер и удаление переживают разрыв соединения и перезапуск вместе.
        if let Some(id) = request {
            tx.execute_batch("CREATE TABLE IF NOT EXISTS completed_clear(id INTEGER PRIMARY KEY)")?;
            if tx.execute("INSERT OR IGNORE INTO completed_clear VALUES (?1)", [id as i64])? == 0 {
                return Ok((None,0));
            }
        }
        if !tx.query_row("SELECT EXISTS(SELECT 1 FROM items WHERE deleted=0 AND pinned=0)", [], |r|r.get::<_,bool>(0))? {
            tx.commit()?;
            return Ok((None,0));
        }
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
    assert!(store.clear(None).is_err());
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
    assert_eq!(store.clear(None)?, (None, 0));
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
    assert_eq!(store.clear(None)?, (None, 0));
    store.clear_permanently()?;
    assert_eq!(store.list(false)?[0].id, id);
    store.set_pinned(&[id], false)?;
    assert!(store.delete(&[id])?.is_some());
    assert!(store.list(false)?.is_empty());
    Ok(())
}

#[test]
fn ids_survive_purge_and_reopen() -> Result<()> {
    let path = std::env::temp_dir().join(format!("copyboard-id-{}-{}.db", std::process::id(), now()));
    let text = |s: &str| NewItem::Text { text: s.into(), html: None };
    let first = {
        let s = Store::open_at(path.clone())?;
        let first = s.add(text("old"), "")?;
        s.clear(None)?;
        s.purge_deleted()?;
        first
    };
    let s = Store::open_at(path.clone())?;
    let next = s.add(text("new"), "")?;
    let stale = s.set_text(first, "stale", None);
    drop(s);
    std::fs::remove_file(path)?;
    assert!(next > first && stale.is_err());
    Ok(())
}

#[test]
fn migration_preserves_rows_and_rolls_back_on_error() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    db.execute_batch(&Store::SCHEMA.replace(" AUTOINCREMENT", ""))?;
    db.execute_batch(
        "INSERT INTO items(id,kind,hash,created,image,thumb,pinned) VALUES(3,1,10,7,X'01',X'02',1);
         INSERT INTO items(id,kind,hash,created,text,html,deleted) VALUES(42,0,11,8,'a','<b>a</b>',9);
         CREATE INDEX items_hash ON items(hash);
         CREATE TABLE conflict(x);
         CREATE INDEX items_created ON conflict(x);",
    )?;
    assert!(Store::migrate(&mut db).is_err());
    assert_eq!(db.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))?, 0);
    assert_eq!(db.query_row("SELECT count(*) FROM items", [], |r| r.get::<_, i32>(0))?, 2);
    db.execute_batch("DROP TABLE conflict")?;
    Store::migrate(&mut db)?;
    Store::migrate(&mut db)?;
    let s = Store { db };
    assert_eq!(s.image(3)?, Some(vec![1]));
    let pin = s.get(3)?.unwrap();
    assert!(pin.pinned && pin.thumb == Some(vec![2]));
    assert!(s.get(42)?.is_none());
    assert_eq!(s.undo(9)?, 1);
    assert_eq!(s.get(42)?.unwrap().html.as_deref(), Some("<b>a</b>"));
    s.clear_permanently()?;
    assert!(s.add(NewItem::Text { text: "next".into(), html: None }, "")? > 42);
    Ok(())
}

#[test]
fn repeated_text_replaces_formatting() -> Result<()> {
    let s = Store::open_at(":memory:".into())?;
    let add = |html: Option<&str>, source| s.add(NewItem::Text {
        text: "ссылка".into(), html: html.map(String::from),
    }, source);
    let id = add(Some("<a href='a'>ссылка</a>"), "browser")?;
    s.set_pinned(&[id], true)?;
    assert_eq!(add(None, "terminal")?, id);
    let plain = s.get(id)?.unwrap();
    assert!(plain.html.is_none() && plain.pinned && plain.source == "terminal");
    let link = Some("<a href='b'>ссылка</a>");
    assert_eq!(add(link, "editor")?, id);
    let items = s.list(true)?;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].html.as_deref(), link);
    assert!(items[0].pinned && items[0].source == "editor");
    Ok(())
}

#[test]
fn summaries_limit_and_order() -> Result<()> {
    let s = Store::open_at(":memory:".into())?;
    let text = "Я🙂".repeat(60);
    s.db.execute(
        "INSERT INTO items(kind, text, hash, created, pinned, deleted, width, height) VALUES
         (0, 'hidden', 1, 2, 1, 3, 0, 0),
         (0, ?1, 2, 2, 0, 0, 0, 0),
         (2, 'a' || char(10) || 'b', 3, 2, 0, 0, 0, 0),
         (1, '', 4, 1, 1, 0, 12, 34)",
        [&text],
    )?;
    assert!(s.summaries(0)?.is_empty());
    let one = s.summaries(1)?;
    assert_eq!(one.len(), 1);
    assert!(one[0].pinned && one[0].preview == "[картинка 12×34]");
    let rows = s.summaries(20)?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [4, 2, 3]);
    assert_eq!(rows[1].preview, "Я🙂".repeat(50));
    assert_eq!(rows[2].preview, "a b");
    Ok(())
}

#[test]
fn history_limit_is_atomic() -> Result<()> {
    let s = Store::open_at(":memory:".into())?;
    let add = |text: &str| s.add_limited(NewItem::Text { text: text.into(), html: None }, "test", 2, 0);
    let pin = add("pin")?.0;
    s.set_pinned(&[pin], true)?;
    let a = add("a")?.0;
    let b = add("b")?.0;
    assert_eq!(add("b")?, (b, 0));
    assert_eq!(add("pin")?, (pin, 0));
    s.db.execute_batch("CREATE TRIGGER refuse BEFORE DELETE ON items
        BEGIN SELECT RAISE(ABORT, 'trim failed'); END;")?;
    assert!(add("new").is_err());
    assert_eq!(s.list(true)?.len(), 3);
    assert!(s.get(pin)?.unwrap().pinned && s.get(a)?.is_some() && s.get(b)?.is_some());
    s.db.execute_batch("DROP TRIGGER refuse; UPDATE items SET created=9999999999999;")?;
    let (new, removed) = add("new")?;
    assert_eq!(removed, 1);
    assert!(s.get(new)?.is_some() && s.get(a)?.is_none() && s.get(pin)?.unwrap().pinned);
    Ok(())
}

#[test]
fn search_follows_history() -> Result<()> {
    let s = Store::open_at(":memory:".into())?;
    let text = "я".repeat(25_000) + "КодОшибки[42].Tail";
    let id = s.add(NewItem::Text { text: text.clone(), html: None }, "Ghostty")?;
    let query = Search::new("ОШИБКИ[42].ta HOST");
    let found = || -> Result<bool> { Ok(s.matches(&query)?.unwrap().contains(&id)) };
    assert!(found()?);
    assert!(Search::new("яяКо").matches(&s.get(id)?.unwrap()));
    assert!(!Search::new(".*").matches(&s.get(id)?.unwrap()));
    s.set_text(id, "fixed", None)?;
    assert!(!found()?);
    s.edit_texts(&[(id, text, None)])?;
    assert!(found()?);
    let batch = s.delete(&[id])?.unwrap();
    assert!(!found()?);
    s.undo(batch)?;
    assert!(found()?);
    Ok(())
}

#[test]
#[ignore = "сравнение поиска в памяти и FTS5 на синтетических логах"]
fn compare_log_search() -> Result<()> {
    use std::time::Instant;
    let s = Store::open_at(":memory:".into())?;
    for i in 0..100 {
        let text = format!("{i} {}{}", "INFO обработка строки\n".repeat(1800),
            if i == 99 { "КодОшибкиЗапроса" } else { "" });
        s.add(NewItem::Text { text, html: None }, "Ghostty")?;
    }
    let rows = s.list(false)?;
    let start = Instant::now();
    s.db.execute_batch("CREATE VIRTUAL TABLE logs USING fts5(text,source,tokenize='trigram');
                         INSERT INTO logs SELECT text,source FROM items")?;
    let build = start.elapsed();
    let start = Instant::now();
    for _ in 0..20 {
        let q = Search::new("ошибки");
        assert_eq!(rows.iter().filter(|it| q.matches(it)).count(), 1);
    }
    let scan = start.elapsed();
    let start = Instant::now();
    for _ in 0..20 {
        assert_eq!(s.db.query_row("SELECT count(*) FROM logs WHERE logs MATCH 'ошибки'", [], |r| r.get::<_, i64>(0))?, 1);
    }
    eprintln!("FTS build {build:?}, scan x20 {scan:?}, FTS x20 {:?}", start.elapsed());
    assert_eq!(s.db.query_row("SELECT count(*) FROM logs WHERE logs MATCH 'ош'", [], |r| r.get::<_, i64>(0))?, 0);
    Ok(())
}

#[test]
fn index_tracks_pins_and_full_search() -> Result<()> {
    let s = Store::open_at(":memory:".into())?;
    for i in 0..130 {
        s.add(NewItem::Text {text: format!("запись-{i:03}"), html: None}, "test")?;
    }
    let index = s.index(false)?;
    assert_eq!(index.len(), 130);
    let oldest = index.last().unwrap().id;
    assert_eq!(oldest, 1);
    assert!(s.matches(&Search::new("  "))?.is_none());
    assert!(s.matches(&Search::new("ЗАПИСЬ-000 TEST"))?.unwrap().contains(&oldest));
    s.set_pinned(&[oldest], true)?;
    assert_eq!(s.index(true)?[0].id, oldest);
    assert_eq!(s.index(false)?[0].id, 130);
    Ok(())
}
