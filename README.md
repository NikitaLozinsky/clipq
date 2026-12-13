<div align="center">

# Copyboard

**История буфера обмена в духе `Win+V` для `bspwm` / `X11` на Rust и GTK4**

[![Rust](https://img.shields.io/badge/Rust-2024%20(1.92%2B)-orange?logo=rust&logoColor=white)](Cargo.toml)
[![GTK4](https://img.shields.io/badge/GTK-4.14%2B-4a86cf?logo=gtk&logoColor=white)](Cargo.toml)
[![SQLite](https://img.shields.io/badge/SQLite-bundled-003b57?logo=sqlite&logoColor=white)](Cargo.toml)
[![X11 / bspwm](https://img.shields.io/badge/WM-bspwm%20%2F%20X11-ff99cc)](src/x11.rs)
[![Version](https://img.shields.io/badge/version-0.5.0-b4befe)](Cargo.toml)

Быстрый резидентный демон и компактное всплывающее окно с мгновенным поиском, вставкой Markdown → HTML, массовым редактированием, распознаванием текста с картинок (Tesseract OCR) и гибким оформлением в палитре Catppuccin Mocha.

</div>

---

## Скриншоты

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/main.png" alt="Главное окно Copyboard" width="100%"/>
      <br/><sub><b>Главное окно:</b> поиск, фильтры, закрепление и миниатюры</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/menu.png" alt="Меню форматов вставки" width="100%"/>
      <br/><sub><b>Меню записи:</b> форматы вставки (Markdown, код, регистр)</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/multiselect.png" alt="Множественное выделение" width="100%"/>
      <br/><sub><b>Множественное выделение:</b> объединение и пакетная правка</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/settings.png" alt="Окно настроек Copyboard" width="100%"/>
      <br/><sub><b>Настройки:</b> обои, прозрачность, шрифт, цвета и карточки</sub>
    </td>
  </tr>
</table>

---

## Возможности

- **Три типа записей** — текст (включая `text/html`), изображения (`PNG` + автогенерация миниатюр), списки файлов (`text/uri-list` и `x-special/gnome-copied-files`).
- **Умная автовставка** — возврат фокуса предыдущему окну через `_NET_ACTIVE_WINDOW` и синтез `Ctrl+V` через `XTest` (в терминалах автоматически `Ctrl+Shift+V` для текста, `Ctrl+V` для картинок и экранированные пути для файлов).
- **Трансформации при вставке** — `Markdown → форматированный HTML`, `Markdown без разметки`, `Блоком кода`, `Одной строкой`, `ВЕРХНИЙ` / `нижний` регистр, пути или имена файлов, вставка PNG как файла, пути или Markdown-ссылки.
- **Пакетная работа** — выделение по одной (`Ctrl+клик`), диапазоном (`Shift+клик` / `Shift+↑ ↓`), объединение с настраиваемым разделителем, массовые правки (обрезка пробелов, сортировка, уникальные строки, регистр, очистка Markdown) и поиск/замена (в том числе по регулярным выражениям).
- **Распознавание текста (OCR)** — извлечение текста с изображений по `Alt+V` / `Ctrl+Alt+V` или через CLI `copyboard ocr ID` с предобработкой (оттенки серого, инверсия тёмных скриншотов, апскейл `×2` перед передачей в `tesseract`).
- **Приватность** — игнорирование записей с подсказкой `x-kde-passwordManagerHint` и копий из указанных `WM_CLASS` (`KeePassXC`, `Bitwarden`, `1Password` по умолчанию).
- **Мягкое удаление с отменой** — удалённые записи и очистка истории помечаются пакетом в SQLite и легко откатываются по `Ctrl+Z` или кнопкой в тосте; удаление анимируется сдвигом и схлопыванием.
- **Кастомизация в реальном времени** — обои окна с размытием и затемнением, прозрачность окна и карточек, шрифт, цвета, стиль индикаторов типа, настраиваемая колонка кнопок на карточке, перетаскивание за шапку.

---

## Скриншоты в Codex CLI и других терминальных агентах

Откройте историю через **Super+V** и выберите снимок.

- **Enter** прикрепляет изображение из буфера. В Ghostty на русской раскладке для этого нужна привязка физической клавиши V. Она помогает и при прямом **Ctrl+V**.
- **Shift+Enter** вставляет абсолютный путь. Codex CLI может сразу превратить его во вложение. Для агентов без поддержки Ctrl+V отключите «Картинки в терминал через Ctrl+V», тогда Enter тоже вставит путь.
- **Alt+Enter** вставляет текстовую ссылку вида `[Скриншот](file:///home/user/Screenshots/shot.png)`. Для открытия файла агенту нужен доступ к локальному каталогу.
- **Alt+V** распознаёт и вставляет текст с картинки.

При вставке файла, пути или ссылки Copyboard ищет побайтно совпадающий PNG в `~/Screenshots`. Если совпадения нет, он создаёт новый файл с правами 0600. Очистка истории эти файлы не удаляет.

В `~/.config/ghostty/config.ghostty` можно закрепить обе комбинации за физической клавишей V.

```ini
keybind = ctrl+key_v=text:\x16
keybind = ctrl+shift+key_v=paste_from_clipboard
```

По умолчанию Copyboard отключает GL и Vulkan для своего окна, чтобы снизить расход памяти. Чтобы выбрать другой режим отрисовки, задайте `GSK_RENDERER` или `GDK_DISABLE` при запуске демона.

## Архитектура

### Модули и связи

```mermaid
flowchart LR
    CLI["CLI (main.rs)<br/>clap / миграция clipq"] -->|"$XDG_RUNTIME_DIR/copyboard.sock"| IPC["IPC-сервер (ipc.rs)<br/>UnixStream + async-channel"]
    IPC --> UI["UI-демон (ui/mod.rs)<br/>GTK4 ApplicationWindow"]

    UI --> Style["Генератор CSS (ui/style.rs)<br/>Catppuccin Mocha + тема"]
    UI --> Settings["Настройки (ui/settings.rs)<br/>применение на лету"]
    UI --> Clip["Буфер обмена (clip.rs)<br/>gdk::Clipboard + миниатюры"]
    UI --> Fmt["Форматы и правка (fmt.rs)<br/>pulldown-cmark + regex"]
    UI --> Store["Хранилище (store.rs)<br/>SQLite WAL + soft-delete"]
    UI --> OCR["OCR (ocr.rs)<br/>предобработка + tesseract"]
    UI --> X11["X11 / bspwm (x11.rs)<br/>XTest + XInput2 + EWMH"]
    Settings --> Config["Конфиг (config.rs)<br/>~/.config/copyboard/config.json"]
```

### Жизненный цикл вызова (`Super+V`) и автовставки

```mermaid
sequenceDiagram
    autonumber
    actor User as Пользователь (sxhkd)
    participant CLI as copyboard CLI
    participant Daemon as Демон (GTK4 + UI)
    participant WM as X11 / bspwm
    participant Target as Активное окно

    User->>CLI: Super+V (copyboard toggle)
    CLI->>Daemon: "toggle <exe_path>" по Unix-сокету
    alt Бинарник пересобран
        Daemon->>Daemon: exec(exe_path, "daemon --then toggle")
    end
    Daemon->>WM: Запомнить _NET_ACTIVE_WINDOW и WM_CLASS
    Daemon->>WM: Одноразовое bspc rule (floating, sticky, геометрия)
    Daemon-->>User: Показать окно, фокус в строку поиска
    User->>Daemon: Выбор записи (Enter / Shift+Enter / Ctrl+Enter)
    Daemon->>Daemon: Установить ContentProvider в gdk::Clipboard
    Daemon->>WM: Спрятать окно, активировать прежнее окно
    WM-->>Target: Вернуть фокус
    Daemon->>Target: XTest: Ctrl+V (или Ctrl+Shift+V в терминале)
```

### Пайплайн захвата буфера и OCR

```mermaid
flowchart TD
    Change["Событие изменения gdk::Clipboard"] --> Guard{"Секрет или ignore_classes?<br/>(x-kde-passwordManagerHint)"}
    Guard -- Да --> Skip["Пропустить копию"]
    Guard -- Нет --> Files{"Есть text/uri-list или<br/>gnome-copied-files?"}
    Files -- Да --> SaveFiles["Сохранить Kind::Files (URI + пути)"]
    Files -- Нет --> Text{"Есть текст<br/>(непустой)?"}
    Text -- Да --> SaveText["Сохранить Kind::Text (+ text/html до 4 МБ)"]
    Text -- Нет --> Image{"Есть PNG / Texture<br/>и включён store_images?"}
    Image -- Да --> Thumb["Генерация миниатюры (image crate)<br/>и сохранение Kind::Image"]
    Image -- Нет --> HtmlFallback["Fallback: text/html -> plain text"]

    OcrTrigger["Alt+V / Ctrl+Alt+V / copyboard ocr"] --> Prep["ocr::prepare():<br/>luma8 -> автоинверсия тёмных -> upscale x2"]
    Prep --> Tess["tesseract stdin stdout -l langs --psm 3"]
    Tess --> Tidy["Очистка пробелов и сохранение в историю"]
    Tidy --> Check{"Запрос ещё актуален?"}
    Check -- Да --> Copy["Копирование или вставка"]
```

---

## Горячие клавиши и управление

**Корзина** сразу очищает историю, сохраняя закреплённые записи. Чтобы удалить закреплённую запись, сначала открепите её (Ctrl+P). Это правило действует и при групповом удалении. Системный буфер обмена не меняется. Последнее удаление можно отменить через Ctrl+Z.

**Шестерёнка** открывает настройки. Кнопка «Найти и заменить» находится справа от счётчика записей (Ctrl+H).

**Булавка в шапке** закрепляет окно поверх других в bspwm. Клик снаружи, Esc и вставка оставляют его открытым. Super+V возвращает фокус. Для выбора адресата переключитесь в нужное приложение, затем нажмите на карточку. Повторное нажатие булавки возвращает автоскрытие. Крестик скрывает окно, снимает закрепление и оставляет демон работать.

**Несколько снимков.** Отметьте картинки через Ctrl+клик или Shift+клик и нажмите Enter либо «Вставить вместе». Copyboard передаст список PNG в порядке копирования. Codex CLI прикрепляет их отдельными изображениями. Если выделить ещё и текст, снимки войдут в сообщение путями.

**Перетаскивание.** Зажмите левую кнопку мыши на карточке и перенесите её в принимающее окно. Если карточка отмечена, переносится вся отмеченная группа. Текст передаётся как текст, картинки и файлы — как файлы. Оригиналы и текущий буфер сохраняются. При начале перетаскивания PNG может сохраниться в `~/Screenshots`, даже если отменить перенос.

**Ограничения захвата.** Для текста и списков файлов действует лимит 16 МиБ, для HTML — 4 МиБ. Если HTML больше лимита, доступный обычный текст сохраняется. Размер PNG ограничен настройкой (по умолчанию 25 МиБ). Для миниатюр и OCR каждая сторона ограничена 16 384 пикселями, а объём пикселей — 128 МиБ при расчёте минимум по 4 байта на пиксель. Это не предел памяти процесса. GTK может выделить память под текстуру, перекодированный PNG или строку до передачи их приложению.

**Текст с картинки.** Кнопка «Текст» под снимком запускает OCR и вставляет результат. В настройках в разделе «Карточки: кнопки» можно включить «„Ссылка“ вместо „Текст“ под картинкой». Горячие клавиши обоих действий остаются доступны.

Если во время OCR изменился буфер, результат останется в истории. Для распознавания из окна то же правило действует при потере фокуса, смене адресата или повторном открытии Copyboard. Команда `copyboard ocr ID` работает и при скрытом окне.

| Клавиши | Действие |
|---|---|
| `Super+V` | Открыть / закрыть окно (через `sxhkd`) |
| `Super+Ctrl+V` | Открыть сразу окно настроек (через `sxhkd`) |
| Набор текста | Мгновенный поиск по словам и `WM_CLASS` источника |
| `Enter`, клик | Вставить как скопировано |
| `Shift+Enter` | Текст без оформления или путь к PNG |
| `Alt+Enter` | Ссылка на PNG в Markdown |
| `Ctrl+Enter`, `ПКМ` | Меню форматов вставки («Вставить как…») |
| `Alt+1` … `Alt+9` | Быстро вставить N-ю запись из видимого списка |
| `Ctrl+C` | Положить в буфер обмена без вставки и скрытия окна |
| `↑` `↓`, `PgUp` / `PgDn` | Навигация по записям |
| `←` `→`, `Ctrl+Tab` | Переключение вкладок (`Все` / `Текст` / `Картинки` / `Файлы` / `★`) |
| `Ctrl+клик`, `Shift+клик`, `Shift+↑ ↓` | Множественное выделение записей |
| `Ctrl+A`, `Ctrl+Space` | Выделить все / переключить выделение текущей записи |
| `Enter` при выделении | Вставить выделенные записи вместе |
| `Ctrl+E` | Редактировать текст или список путей записи |
| `Ctrl+H` | Найти и заменить (поддержка RegExp и учёта регистра) |
| `Ctrl+P` | Закрепить / открепить запись |
| `Del` | Удалить незакреплённые из выбранных (с отменой) |
| `Ctrl+Shift+Del` | Очистить всю историю, кроме закреплённых |
| `Ctrl+Z` | Отменить последнее удаление или правку |
| `Alt+V` | Распознать текст с картинки (Tesseract OCR) и вставить |
| `Ctrl+Alt+V` | Распознать текст с картинки, положить в буфер и открыть правку (`Ctrl+S` обновляет запись и буфер) |
| `Ctrl+,` | Открыть / закрыть настройки |
| `Esc` | Поэтапно: снять выделение → очистить поиск → закрыть окно |

> Подсказка по клавишам также доступна прямо в шапке окна по кнопке **`?`**.

---

## Команды CLI

```bash
copyboard [toggle|show|settings|hide]   # управление окном (по умолчанию toggle)
copyboard daemon [--then show]          # запуск фонового демона без окна
copyboard list [-n 20]                  # вывести последние записи из SQLite
copyboard copy <ID> [-f md-rich]        # положить запись в буфер в заданном формате
copyboard ocr <ID>                      # распознать текст на картинке-записи в буфер
copyboard clear                         # удалить только незакреплённые записи
copyboard quit                          # корректно завершить демон
```

<details>
<summary><b>Доступные форматы для <code>copyboard copy ID -f &lt;FMT&gt;</code></b></summary>

| Идентификатор | Описание |
|---|---|
| `original` | Как скопировано (по умолчанию) |
| `plain` | Простой текст без HTML |
| `md-rich` | Markdown → форматированный `text/html` + `text/plain` |
| `md-strip` | Markdown → чистый текст без разметки |
| `md-raw` | Исходный Markdown как `text/plain` |
| `code` | Обёрнуть в блок кода ```` ``` ... ``` ```` |
| `oneline` | Склеить в одну строку |
| `upper` / `lower` | Верхний / нижний регистр |
| `paths` / `names` | Для файлов: пути построчно / только имена файлов |
| `image-file` / `image-path` / `image-link` | PNG как файл, абсолютный путь или Markdown-ссылка |

</details>

---

## Сборка и настройка

### Системные зависимости (Arch Linux)

- **Rust** `1.92+` (edition `2024`)
- **GTK4** `4.14+` (`gtk4`)
- **Tesseract OCR** (опционально, для `Alt+V` / `copyboard ocr`):

```bash
sudo pacman -S gtk4 tesseract tesseract-data-rus tesseract-data-eng
```

> Вместо системных языковых пакетов можно положить файлы `*.traineddata` (например, из [tessdata_best](https://github.com/tesseract-ocr/tessdata_best)) в `~/.local/share/copyboard/tessdata/`.

### Сборка из исходников

```bash
git clone https://github.com/NikitaLozinsky/clipq.git
cd clipq
cargo build --release
```

Собранный бинарник будет находиться в `target/release/copyboard`. При запуске новой версии команды `toggle` / `show` / `settings` автоматически перезапустят работающий демон свежим бинарником (`maybe_reexec`).

### Интеграция с `bspwm` и `sxhkd`

В `~/.config/bspwm/bspwmrc`:

```sh
copyboard daemon &
```

В `~/.config/sxhkd/sxhkdrc`:

```sh
super + v
    copyboard toggle

super + ctrl + v
    copyboard settings
```

> В `bspwm` окно открывается с одноразовым правилом `state=floating sticky=on focus=on`, а опция «прятать при потере фокуса» по умолчанию отключена, чтобы окно не исчезало при `focus_follows_pointer` — вместо этого используется неблокирующий глобальный перехват кликов через `XInput2` (`hide_on_click_outside`).

---

## Файлы и структура проекта

### Расположение пользовательских данных

| Назначение | Путь |
|---|---|
| Настройки | `~/.config/copyboard/config.json` |
| База истории (SQLite) | `~/.local/share/copyboard/history.db` |
| Пользовательские модели OCR | `~/.local/share/copyboard/tessdata/` |
| Экспортированные PNG | `~/Screenshots/` |
| Кэш SVG-иконок | `~/.cache/copyboard/` |
| IPC-сокет демона | `$XDG_RUNTIME_DIR/copyboard.sock` |

При первом запуске каталоги прежнего имени `clipq` (`~/.config/clipq`, `~/.local/share/clipq`) переносятся автоматически.

### Исходный код

| Путь | Назначение |
|---|---|
| [`src/main.rs`](src/main.rs) | Разбор CLI (`clap`), запуск демона, миграция `clipq → copyboard` |
| [`src/ipc.rs`](src/ipc.rs) | Клиент и сервер однострочного протокола через `UnixListener` |
| [`src/store.rs`](src/store.rs) | SQLite-хранилище (`WAL`), дедупликация по хэшу, мягкое удаление |
| [`src/clip.rs`](src/clip.rs) | Асинхронное чтение `gdk::Clipboard`, `ContentProvider`, миниатюры PNG |
| [`src/fmt.rs`](src/fmt.rs) | Форматы вставки `PasteFmt`, массовые правки `EditOp`, `pulldown-cmark`, `regex` |
| [`src/ocr.rs`](src/ocr.rs) | Подготовка изображения и распознавание через `tesseract` |
| [`src/x11.rs`](src/x11.rs) | `x11rb`: активное окно, `WM_CLASS`, позиция курсора, `XTest`, `XInput2` |
| [`src/config.rs`](src/config.rs) | Сериализация конфигурации с `#[serde(default)]` и миграцией настроек |
| [`src/ui/mod.rs`](src/ui/mod.rs) | Главное окно, поиск, фильтры, карточки, выделение, тосты, шпаргалка |
| [`src/ui/settings.rs`](src/ui/settings.rs) | Страница настроек внешнего вида, карточек и поведения |
| [`src/ui/style.rs`](src/ui/style.rs) | Генерация динамического CSS на базе Catppuccin Mocha |
| [`icons/`](icons/) | Встроенные символические SVG-иконки (`cb-*.svg`) |
