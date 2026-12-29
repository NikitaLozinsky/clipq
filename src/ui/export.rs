//! Чтение PNG и работа с каталогом идут в фоне. Результат публикует главный поток.
use super::*;
use gdk::subclass::prelude::ContentProviderImpl;
use gtk4::subclass::prelude::*;

impl Ui {
    pub(super) async fn paths(
        self: &Rc<Self>,
        items: &[Item],
        interactive: bool,
    ) -> Result<HashMap<i64, String>> {
        let ids: Vec<_> = items
            .iter()
            .filter(|i| i.kind == Kind::Image)
            .map(|i| i.id)
            .collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let target = self.prev_window.get();
        let session = self.session.get();
        let generation = self.capture_gen.get();
        let owner = self.x.as_ref().map(|x| x.clipboard_owner()).transpose()?;
        let active = self.x.as_ref().and_then(|x| x.active_window());
        let paths = worker(ids).await?;
        anyhow::ensure!(
            generation == self.capture_gen.get()
                && session == self.session.get()
                && owner == self.x.as_ref().map(|x| x.clipboard_owner()).transpose()?
                && active == self.x.as_ref().and_then(|x| x.active_window())
                && (!interactive
                    || (self.win.is_visible()
                        && self.win.is_active()
                        && self.stack.visible_child_name().as_deref() == Some("list")
                        && target == self.prev_window.get()))
                && (!interactive
                    || self
                        .items
                        .borrow()
                        .iter()
                        .filter(|i| paths.contains_key(&i.id))
                        .count()
                        == paths.len()),
            "Экспорт отменён — изменился буфер или окно"
        );
        Ok(paths)
    }
}

async fn worker(ids: Vec<i64>) -> Result<HashMap<i64, String>> {
    gio::spawn_blocking(move || commands::export(ids))
        .await
        .map_err(|_| anyhow::anyhow!("Ошибка экспорта"))?
}

pub(super) fn group(
    items: &[Item],
    separator: &str,
    paths: bool,
    quote: bool,
    files: &HashMap<i64, String>,
) -> Result<gdk::ContentProvider> {
    Ok(
        match clip::transfer(items, separator, paths, quote, |id| {
            files
                .get(&id)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("Снимок недоступен"))
        })? {
            clip::Transfer::Files(uris) => clip::provider_files(&uris),
            clip::Transfer::Text(text) => clip::provider_text(&text, None),
        },
    )
}

// DragSource::prepare синхронный. Откладываем экспорт до запроса MIME от получателя.
#[derive(Default)]
pub struct Drag {
    data: std::cell::OnceCell<(Vec<Item>, String)>,
}

#[glib::object_subclass]
impl ObjectSubclass for Drag {
    const NAME: &'static str = "CopyboardDrag";
    type Type = DragProvider;
    type ParentType = gdk::ContentProvider;
}
impl ObjectImpl for Drag {}
glib::wrapper! {
    pub struct DragProvider(ObjectSubclass<Drag>) @extends gdk::ContentProvider;
}

pub(super) fn drag(items: Vec<Item>, separator: String) -> gdk::ContentProvider {
    let obj: DragProvider = glib::Object::new();
    obj.imp().data.set((items, separator)).unwrap();
    obj.upcast()
}

impl ContentProviderImpl for Drag {
    fn formats(&self) -> gdk::ContentFormats {
        let mut types = vec!["text/plain;charset=utf-8", "text/plain"];
        if !self
            .data
            .get()
            .unwrap()
            .0
            .iter()
            .any(|i| i.kind == Kind::Text)
        {
            types.extend(["text/uri-list", "x-special/gnome-copied-files"]);
        }
        gdk::ContentFormats::new(&types)
    }
    fn write_mime_type_future(
        &self,
        mime: &str,
        stream: &gio::OutputStream,
        priority: glib::Priority,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), glib::Error>> + 'static>>
    {
        let obj = self.obj().clone();
        let stream = stream.clone();
        let mime = mime.to_owned();
        Box::pin(async move {
            let (items, sep) = obj.imp().data.get().unwrap();
            let ids = items
                .iter()
                .filter(|i| i.kind == Kind::Image)
                .map(|i| i.id)
                .collect();
            let fail =
                |e: anyhow::Error| glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string());
            let files = worker(ids).await.map_err(fail)?;
            let data = clip::transfer(items, sep, false, false, |id| Ok(files[&id].clone()))
                .map_err(fail)?;
            let bytes = match data {
                clip::Transfer::Text(s) => s,
                clip::Transfer::Files(v) => match mime.as_str() {
                    "text/uri-list" => v.join("\r\n") + "\r\n",
                    "x-special/gnome-copied-files" => format!("copy\n{}", v.join("\n")),
                    _ => fmt::file_paths(&v, false),
                },
            };
            match stream.write_all_future(bytes.into_bytes(), priority).await {
                Ok((_, _, None)) => Ok(()),
                Ok((_, _, Some(e))) | Err((_, e)) => Err(e),
            }
        })
    }
}
