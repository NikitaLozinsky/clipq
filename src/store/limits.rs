use super::{NewItem, Store};
use anyhow::{Result, ensure};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Forecast {
    pub total: i64,
    pub pinned: i64,
    pub freed: i64,
    pub victims: Vec<i64>,
}

impl Store {
    pub fn forecast(&self, count: usize, bytes: i64, newest: Option<i64>) -> Result<Forecast> {
        ensure!(count > 0 && bytes >= 0, "Неверный лимит истории");
        // octet_length не загружает содержимое BLOB в Rust и учитывает UTF-8.
        let mut st=self.db.prepare(
            "SELECT id,pinned,octet_length(text)+coalesce(octet_length(html),0)+
                octet_length(uris)+coalesce(octet_length(image),0)+coalesce(octet_length(thumb),0)+octet_length(source)
             FROM items WHERE deleted=0 ORDER BY pinned DESC,(id=?1) DESC,created DESC,id DESC")?;
        let mut rows = st.query([newest])?;
        let mut plan = Forecast::default();
        let mut left = count;
        while let Some(row) = rows.next()? {
            let size: i64 = row.get(2)?;
            plan.total += size;
            if row.get::<_, bool>(1)? {
                plan.pinned += size;
            } else if left == 0 || (bytes > 0 && plan.total > bytes) {
                plan.victims.push(row.get(0)?);
                plan.freed += size;
            } else {
                left -= 1;
            }
        }
        Ok(plan)
    }

    fn trim(&self, plan: &Forecast) -> Result<()> {
        let mut delete = self
            .db
            .prepare("DELETE FROM items WHERE id=?1 AND pinned=0 AND deleted=0")?;
        for id in &plan.victims {
            ensure!(delete.execute([id])? == 1, "История изменилась");
        }
        Ok(())
    }

    pub fn apply_limits(
        &self,
        count: usize,
        bytes: i64,
        expected: &Forecast,
        save: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        ensure!(
            self.forecast(count, bytes, None)? == *expected,
            "История изменилась. Проверьте новый прогноз"
        );
        self.trim(expected)?;
        save()?;
        tx.commit()?;
        Ok(())
    }

    pub fn add_limited(
        &self,
        item: NewItem,
        source: &str,
        limit: usize,
        bytes: i64,
    ) -> Result<(i64, usize)> {
        ensure!(limit > 0, "Нулевой лимит истории");
        let tx = self.db.unchecked_transaction()?;
        let id = self.add(item, source)?;
        let removed = if bytes == 0 {
            tx.execute(
                "DELETE FROM items WHERE id IN (
                 SELECT id FROM items WHERE pinned = 0 AND deleted = 0
                 ORDER BY (id = ?1) DESC, created DESC, id DESC LIMIT -1 OFFSET ?2)",
                rusqlite::params![id, i64::try_from(limit)?],
            )?
        } else {
            let plan = self.forecast(limit, bytes, Some(id))?;
            ensure!(
                !plan.victims.contains(&id),
                "Не хватает лимита истории с учётом закреплённых записей"
            );
            self.trim(&plan)?;
            plan.victims.len()
        };
        tx.commit()?;
        Ok((id, removed))
    }
}

#[test]
fn bytes_and_consent() -> Result<()> {
    let s = Store::open_at(":memory:".into())?;
    let add = |item| s.add_limited(item, "", 10, 0);
    let (pin, _) = add(NewItem::Text {
        text: "Я".into(),
        html: Some("<b>Я</b>".into()),
    })?;
    s.set_pinned(&[pin], true)?;
    let (file, _) = add(NewItem::Files {
        uris: vec!["file:///a".into(), "file:///b".into()],
    })?;
    let (png, _) = add(NewItem::Image {
        png: vec![1; 30],
        thumb: vec![2; 7],
        width: 1,
        height: 1,
    })?;
    let draft = s.forecast(1, 0, None)?;
    assert_eq!((draft.total, draft.pinned, draft.freed), (72, 11, 24));
    assert_eq!(draft.victims, [file]);
    assert!(s.get(file)?.is_some());
    assert!(
        s.apply_limits(1, 0, &draft, || anyhow::bail!("save failed"))
            .is_err()
    );
    assert!(s.get(file)?.is_some());
    let plan = s.forecast(10, 10, None)?;
    assert_eq!(plan.victims, [png, file]);
    s.apply_limits(10, 10, &plan, || Ok(()))?;
    assert!(s.get(pin)?.unwrap().pinned);
    assert!(s.apply_limits(1, 0, &draft, || Ok(())).is_err());
    for source in ["capture", "текст с картинки", "copyboard"] {
        let text = |n| NewItem::Text {
            text: source.repeat(n),
            html: None,
        };
        let (id, _) = s.add_limited(text(1), source, 10, 80)?;
        assert!(s.add_limited(text(100), source, 10, 80).is_err());
        assert!(s.get(id)?.is_some());
        assert!(s.forecast(10, 80, None)?.total <= 80);
    }
    Ok(())
}

#[test]
fn repeated_clear_preserves_new_items_and_undo() -> Result<()> {
    let s = Store::open_at(":memory:".into())?;
    let add = |text: &str| {
        s.add(
            NewItem::Text {
                text: text.into(),
                html: None,
            },
            "",
        )
    };
    assert_eq!(s.clear(Some(1))?, (None, 0));
    let first = add("first")?;
    assert_eq!(s.clear(Some(1))?, (None, 0));
    assert!(s.get(first)?.is_some());
    let batch = s.clear(Some(2))?.0.unwrap();
    let next = add("next")?;
    assert_eq!(s.clear(Some(2))?, (None, 0));
    assert!(s.get(next)?.is_some());
    assert_eq!(s.undo(batch)?, 1);
    Ok(())
}
