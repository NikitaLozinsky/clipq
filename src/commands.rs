//! Подготовка данных и операции с историей без владения окном или буфером.
use crate::fmt::{self, PasteFmt, PastePlan, TextOut};
use crate::store::{self, Item, Kind, Store};
use anyhow::Result;
use std::collections::BTreeSet;

pub enum Undo {
    Delete(i64),
    Edit(Vec<(i64, String, Option<String>)>),
}

impl Undo {
    pub fn apply(&self, store: &Store) -> Result<usize> {
        match self {
            Self::Delete(batch) => store.undo(*batch),
            Self::Edit(old) => store.edit_texts(old).map(|_| old.len()),
        }
    }
}

pub fn refresh(
    store: &Store,
    pinned: bool,
    checked: &mut BTreeSet<i64>,
) -> Result<(Vec<Item>, BTreeSet<i64>)> {
    let items = store.list(pinned)?;
    let ids: BTreeSet<_> = items.iter().map(|i| i.id).collect();
    checked.retain(|id| ids.contains(id));
    Ok((items, ids))
}

pub fn clear(
    store: &Store,
    checked: &mut BTreeSet<i64>,
    request: Option<u64>,
) -> Result<Option<(Undo, usize)>> {
    let (batch, n) = store.clear(request)?;
    Ok(batch.map(|id| {
        checked.clear();
        (Undo::Delete(id), n)
    }))
}

pub enum Payload {
    Text(TextOut),
    Files(Vec<String>),
    Image(Vec<u8>),
}

pub fn prepare(store: &Store, it: &Item, plan: &PastePlan) -> Result<Payload> {
    let plain = |text| Payload::Text(TextOut { text, html: None });
    let f = plan.format;
    Ok(match it.kind {
        Kind::Text => Payload::Text(fmt::text_for_paste(&it.text, it.html.as_deref(), f)),
        Kind::Files if plan.quote_paths => plain(fmt::file_paths(&it.uris, true)),
        Kind::Files => match f {
            PasteFmt::Plain | PasteFmt::Paths => plain(it.text.clone()),
            PasteFmt::Names => plain(
                it.text
                    .lines()
                    .map(|p| {
                        std::path::Path::new(p)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(p)
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            _ => Payload::Files(it.uris.clone()),
        },
        Kind::Image => {
            let png = store
                .image(it.id)?
                .ok_or_else(|| anyhow::anyhow!("Снимок недоступен"))?;
            match f {
                PasteFmt::ImageFile => Payload::Files(vec![store::path_to_uri(&save_png(&png)?)]),
                PasteFmt::ImageLink => plain(format!(
                    "[Скриншот]({})",
                    store::path_to_uri(&save_png(&png)?)
                )),
                PasteFmt::ImagePath => {
                    let path = save_png(&png)?;
                    plain(if plan.quote_paths {
                        fmt::shell_quote(&path)
                    } else {
                        path
                    })
                }
                _ => Payload::Image(png),
            }
        }
    })
}
pub fn save_png(png: &[u8]) -> Result<String> {
    let home = dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Нет домашнего каталога"))?;
    let path = screenshot(&home.join("Screenshots"), png)?;
    path.into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("Путь не в UTF-8"))
}

fn screenshot(dir: &std::path::Path, png: &[u8]) -> Result<std::path::PathBuf> {
    use std::fs;
    use std::io::{ErrorKind, Read, Write};
    use std::os::unix::fs::OpenOptionsExt;

    fs::create_dir_all(dir)?;
    // Flameshot уже сохранил снимок. Сравниваем содержимое, а не время создания.
    let mut buffer = [0; 65536];
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            && entry
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() == png.len() as u64)
            && let Ok(mut file) = fs::File::open(&path)
            && png.chunks(buffer.len()).all(|chunk| {
                let buf = &mut buffer[..chunk.len()];
                file.read_exact(buf).is_ok() && buf == chunk
            })
        {
            return Ok(path);
        }
    }
    let now = store::now();
    for n in 0..100 {
        let path = dir.join(format!("copyboard-{}.png", now + n));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(mut file) => {
                if let Err(e) = file.write_all(png) {
                    let _ = fs::remove_file(path);
                    return Err(e.into());
                }
                return Ok(path);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("Не удалось подобрать имя PNG")
}

#[test]
fn screenshot_reuses_only_identical_files() -> Result<()> {
    let dir =
        std::env::temp_dir().join(format!("copyboard-{}-{}", std::process::id(), store::now()));
    std::fs::create_dir(&dir)?;
    let original = dir.join("первый снимок.png");
    std::fs::write(&original, b"abc")?;
    assert_eq!(screenshot(&dir, b"abc")?, original);
    let other = screenshot(&dir, b"xyz")?;
    assert_ne!(original, other);
    assert_eq!(screenshot(&dir, b"xyz")?, other);
    assert_eq!(std::fs::read(original)?, b"abc");
    let mut large = vec![0; 70_000];
    let first = screenshot(&dir, &large)?;
    large[69_999] = 1;
    assert_ne!(screenshot(&dir, &large)?, first);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

pub fn copy_request(store: &Store, args: &str) -> Result<(Item, PasteFmt), &'static str> {
    let (id, format) = args.split_once(' ').ok_or("нужны ID и формат")?;
    let id = id.parse().map_err(|_| "неверный ID")?;
    let f = PasteFmt::from_id(format).ok_or("неизвестный формат")?;
    let item = store
        .get(id)
        .map_err(|_| "ошибка чтения истории")?
        .ok_or("запись недоступна")?;
    if (f != PasteFmt::Plain || item.kind == Kind::Image)
        && !PasteFmt::for_kind(item.kind, item.html.is_some()).contains(&f)
    {
        return Err("формат не подходит для этой записи");
    }
    Ok((item, f))
}

#[test]
fn history_without_gtk() -> Result<()> {
    use crate::{config::Config, store::NewItem};
    let store = Store::open_at(":memory:".into())?;
    let add = |s: &str| {
        store.add_limited(
            NewItem::Text {
                text: s.into(),
                html: None,
            },
            "",
            10,
            0,
        )
    };
    let (a, _) = add("one")?;
    let (b, _) = add("two")?;
    let mut checked = BTreeSet::from([a, b]);
    add("three")?;
    let (items, _) = refresh(&store, false, &mut checked)?;
    assert_eq!(checked, BTreeSet::from([a, b]));
    let (item, f) = copy_request(&store, &format!("{b} original")).unwrap();
    let plan = fmt::paste_plan(item.kind, f, false, "ghostty", &Config::default()).unwrap();
    assert!(plan.keys == fmt::PasteKeys::CopyOnly);
    for i in [&item, items.iter().find(|i| i.id == b).unwrap()] {
        let Payload::Text(out) = prepare(&store, i, &plan)? else {
            panic!()
        };
        assert_eq!(out.text, "two");
    }
    assert!(copy_request(&store, &format!("{b} image-link")).is_err());
    store.set_pinned(&[a], true)?;
    let (undo, n) = clear(&store, &mut checked, None)?.unwrap();
    assert_eq!(n, 2);
    assert!(checked.is_empty());
    assert!(store.get(a)?.is_some());
    assert!(copy_request(&store, &format!("{b} original")).is_err());
    assert_eq!(undo.apply(&store)?, 2);
    assert_eq!(store.list(false)?.len(), 3);
    store.set_text(b, "edited", None)?;
    Undo::Edit(vec![(b, "two".into(), None)]).apply(&store)?;
    assert_eq!(store.get(b)?.unwrap().text, "two");
    Ok(())
}
