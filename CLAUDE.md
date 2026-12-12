# Copyboard — заметки для работы над проектом

История буфера обмена в духе Win+V для bspwm/X11 (Rust 2024 + GTK4 0.11, SQLite).
Общие правила рабочего стола — в `~/CLAUDE.md` (отвечать по-русски, бэкапы dotfiles, тестовые окна hktest и т.д.).
Описание для пользователя — `README.md`.

## Имена

- Каталог — `~/RustroverProjects/clipq` (прежнее название; не переименовывать, пока проект открыт в RustRover).
- Крейт, бинарник, класс окна X11, сокет — `copyboard`. Название в интерфейсе — «Copyboard».
- Старые `~/.config/clipq` и `~/.local/share/clipq` переносит `migrate()` в `main.rs`.

## Устройство

| Файл | Что внутри |
|---|---|
| `src/main.rs` | CLI (clap): `toggle` (по умолчанию), `show`, `settings`, `hide`, `daemon [--then …]`, `list`, `copy ID -f FMT`, `clear [--all]`, `quit` |
| `src/ipc.rs` | сокет `$XDG_RUNTIME_DIR/copyboard.sock`, одна строка — одна команда; `toggle <путь к exe>` |
| `src/store.rs` | SQLite `~/.local/share/copyboard/history.db`; мягкое удаление (`deleted` = номер пакета) для отмены |
| `src/clip.rs` | чтение буфера (файлы → текст+HTML → картинка), `provider_*` для вставки, миниатюры через `image` |
| `src/fmt.rs` | форматы вставки `PasteFmt`, массовые правки `EditOp`, markdown (pulldown-cmark), склонения; юнит-тесты |
| `src/x11.rs` | x11rb: активное окно, WM_CLASS, курсор, `_NET_ACTIVE_WINDOW`, Ctrl+V через XTest; `watch_clicks` — клики по всему сеансу (XInput2 raw, без захвата) для «прятать при клике мимо» |
| `src/ocr.rs` | текст с картинок: внешний `tesseract` (stdin→stdout), предобработка (серый, инверсия тёмных, ×2), модели — `~/.local/share/copyboard/tessdata` |
| `src/config.rs` | `~/.config/copyboard/config.json`, `#[serde(default)]` — новые поля добавлять с умолчанием |
| `src/ui/mod.rs` | окно: шапка, поиск, фильтры, карточки, выделение Ctrl/Shift, правка, найти/заменить, тосты с отменой, шпаргалка «?» (`SHORTCUTS`) |
| `src/ui/settings.rs` | страница настроек; пояснение пункта — в подсказке при наведении (`row(title, Some(hint), …)`) |
| `src/ui/style.rs` | весь CSS генерируется из настроек; палитра Catppuccin Mocha + акцент `#ff99cc` |
| `icons/` | свои SVG-значки, вшиваются `include_bytes!` и пишутся в `~/.cache/copyboard/icons` |

Один процесс-демон держит скрытое окно и владеет содержимым буфера после вставки. Окно показывается
одноразовым правилом bspwm (`place_window`), рамка bspwm снимается после показа.

## Запуск и проверка

- Сборка: `cargo build` (Build в RustRover). Тесты: `cargo test`.
- `~/bin/copyboard` запускает самую свежую из `target/{release,debug}/copyboard`. Работающий демон, получив
  `toggle` от пересобранного бинарника, сам делает `exec` нового — после сборки достаточно `copyboard show`.
- Демон обычно запущен на хосте (из sxhkd/bspwmrc). Команды из клетки уходят в него через сокет — так видно
  настоящую отрисовку. Свой демон из клетки запускать только если хостового нет, и потом `copyboard quit`.
- Снимок окна: `W=$(xdotool search --classname '^copyboard$' | head -1); eval $(xdotool getwindowgeometry --shell $W);
  import -window root -crop ${WIDTH}x${HEIGHT}+$X+$Y +repage файл.png`. После — `copyboard hide`.
- Форматы вставки без нажатий: `copyboard list`, `copyboard copy ID -f md-rich`, затем
  `xclip -selection clipboard -o -t TARGETS|text/html|UTF8_STRING < /dev/null`.
- Клики с модификаторами: `xdotool mousemove X Y keydown ctrl click 1 keyup ctrl`, всегда с
  `trap 'xdotool keyup ctrl keyup shift; python3 ~/bin/keys-reset' EXIT`, только когда в фокусе окно copyboard.
- Ширину вёрстки проверять: всё на страницах `Stack` (оверлей) не должно быть шире окна (640 px по умолчанию),
  иначе GTK обрезает справа. Длинные подписи — `set_wrap`/`ellipsize`, ряды кнопок — в две строки.

## Грабли

- **Значки.** Тема пользователя `dracula-icons-main` не установлена, а GTK4 не ищет в Adwaita: видны только
  значки, встроенные в GTK (`gresource list /usr/lib/libgtk-4.so.1 | grep icons/`). Брать оттуда, иначе — свой
  SVG в `icons/` с префиксом `cb-` и строкой в `ICONS` (`ui/mod.rs`).
- **В клетке** SVG из тем не грузятся (glycin/bwrap), там пустые значки — не ошибка проекта. Проверять отрисовку
  через хостовый демон.
- **Фокус следует за мышью** (bspwm): «прятать при потере фокуса» по умолчанию выключено, иначе окно пропадает,
  когда курсор уходит.
- Клики мимо окна: всплывающие меню и шпаргалка GTK — отдельные X-окна с тем же WM_CLASS `copyboard`, поэтому
  свои клики отличаются по классу/PID. Отладка — `COPYBOARD_DEBUG=1 copyboard daemon` печатает каждый клик.
- Сочетания букв сравнивать через `translate_key(code, 0, 0)` (латинская раскладка), иначе при русской не работают.
- ← → переключают вкладки только при пустом поиске — иначе это курсор в тексте.
- OCR: системных моделей кроме `afr`/`osd` нет; rus/eng скачаны в пользовательский tessdata. Проверка без нажатий —
  `copyboard ocr ID`, затем `xclip -selection clipboard -o`.
- Анимация удаления: строка в `gtk4::Revealer` (схлопывание) + CSS-классы `leaving` (transform/opacity) и
  `collapsing`; запись удаляется из базы сразу, `refresh()` — после анимации (`animate_out`). Проверять записью
  `ffmpeg -f x11grab` и раскладкой кадров `tile`.
- `in_clipboard` — запись, которую copyboard сейчас держит в буфере; сбрасывается при чужом копировании.
  Сохранение правки такой записи обновляет и буфер (Ctrl+Alt+V → правка → Ctrl+S).
- Перезапуск демона стирает навсегда записи, удалённые мягко (`purge_deleted`), и заново захватывает текущий
  буфер (его держит CopyQ) — удалённая тестовая запись может вернуться.
- Тестовые картинки с текстом: `magick … -font "$(fc-match -f '%{file}' 'Noto Sans')"` (имя `DejaVu-Sans` magick не находит),
  в буфер — `timeout 3 xclip -selection clipboard -t image/png -i файл.png` в фоне.
- Коммиты — по-русски, по одной теме; на заметную версию — аннотированный тег `vX.Y.Z` (+ версия в `Cargo.toml`).
- `ListBox` с фильтром: строка ↔ запись по `row.index()` в `self.items`; не держать `items.borrow()` во время
  `list.append` (вызовется фильтр).
- `Overlay` не учитывает ширину оверлеев: слишком широкий `Stack` не растягивает окно, а обрезается.
- Ctrl/Shift+клик ловит `GestureClick` на списке в фазе Capture (`Claimed`, чтобы строка не активировалась).
- Удаление файлов (`rm`) в командах останавливает проверка безопасности и ждёт пользователя — обходиться без него
  (перезапись, `mv`, новые каталоги).
- Перетаскивание окна за шапку (`drag_by`): окно плавающее, bspwm выполняет `ConfigureWindow` от клиента.
  Смещение `GestureDrag` при этом ≈ 0 (виджет едет вместе с курсором) — считать по курсору и положению окна из X.
- `.idea/workspace.xml` и прочее в `.idea/` правит RustRover; трогать только `.idea/.name` и `.run/*.run.xml`.
