<a name="top"></a>
<h1 align="center">Copyboard</h1>
<p align="center">Search your X11 clipboard history and paste text, screenshots or files in the format you need.</p>
<p align="center">История буфера X11 с поиском и выбором формата вставки для текста, снимков и файлов.</p>
<p align="center"><i>Rust 2024 · GTK 4 · SQLite · bspwm · X11</i></p>

<p align="center">
  <a href="https://github.com/NikitaLozinsky/clipq/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/NikitaLozinsky/clipq?style=flat-square&amp;color=C69A54"></a>
  <a href="https://github.com/NikitaLozinsky/clipq/issues"><img alt="GitHub issues" src="https://img.shields.io/github/issues/NikitaLozinsky/clipq?style=flat-square&amp;color=C69A54"></a>
</p>
<p align="center">
  <a href="Cargo.toml"><img alt="Rust 1.92+" src="https://img.shields.io/badge/Rust-1.92%2B-B65A35?style=flat-square"></a>
  <a href="Cargo.toml"><img alt="GTK 4.14+" src="https://img.shields.io/badge/GTK-4.14%2B-467689?style=flat-square"></a>
  <a href="src/store.rs"><img alt="SQLite bundled" src="https://img.shields.io/badge/SQLite-bundled-35645D?style=flat-square"></a>
  <a href="src/x11.rs"><img alt="X11 and bspwm" src="https://img.shields.io/badge/X11-bspwm-725498?style=flat-square"></a>
  <a href="#english"><img alt="English and Russian documentation" src="https://img.shields.io/badge/Docs-EN%20%2F%20RU-507360?style=flat-square"></a>
</p>

<p align="center">
  <a href="#english">English</a> · <a href="#files">File paste</a> · <a href="#architecture">Architecture</a> · <a href="#install">Installation</a><br>
  <a href="#русский">Русский</a> · <a href="#файлы">Вставка файлов</a> · <a href="#архитектура">Архитектура</a> · <a href="#setup">Установка</a>
</p>
<p align="center"><img src="docs/screenshots/main.png" width="48%" alt="Copyboard clipboard history and search / История и поиск Copyboard">
<img src="docs/screenshots/settings.png" width="48%" alt="Appearance settings / Настройки оформления"></p>

## English

### Overview

Copyboard keeps a searchable history on your computer. Press **Super+V** after binding the shortcut, type a few words or an application class, then press **Enter**. The interface is in Russian. This guide covers Linux with X11 and bspwm.

This guide covers [`master` since v0.5.0](https://github.com/NikitaLozinsky/clipq/compare/v0.5.0...master). Build from the branch for file actions, capture pause, storage limits and faster history browsing. The package still reports `0.5.0`.

### Features

| Area | What you can do |
|---|---|
| History | Search by words or source, filter by type and pin frequently used items. |
| Text | Paste Markdown as HTML, strip formatting, wrap code or change case. |
| Files | Paste files, names or paths. Drag a selection into another window. |
| Screenshots | Paste pixels, export PNG, make Markdown links or extract text with Tesseract. |
| Selection | Merge items, replace text with a regular expression and undo the last batch. |
| Window | Pin the window, change fonts, colours, background, opacity and card buttons. |
| Agents | Paste paths with **Ctrl+V** or choose file contents with **Super+V**. |
| Privacy | Pause capture with **Ⅱ** for 5, 15 or 60 minutes or resume manually. |

**Large histories.** With more than 96 entries, Copyboard builds cards in batches of 32 as you scroll. Search covers the full text and source of every active entry. With an empty search box, **Ctrl+A** selects all entries in the current filter, including those below the loaded cards. A new copy keeps your selected entry if it is still in history.

### Example

Copy `notes.md` containing `**Build passed**` in Thunar. In an agent prompt, **Ctrl+V** inserts the local path. To share the contents, press **Super+V** and choose **Исходник** for `**Build passed**` or **С оформлением** for **Build passed** in an HTML editor. A plain text field receives `Build passed` with the latter option.

<details>
<summary>Paste menu and selection</summary>

![Paste formats](docs/screenshots/menu.png)

![Multiple selection](docs/screenshots/multiselect.png)

</details>

### Architecture

The GTK daemon watches the clipboard and owns the content it provides. Window commands use a Unix socket. The list command reads SQLite directly. [Capture pause](src/ui/pause.rs) survives restarts. [File actions](src/file_content.rs) read the file when you choose an action. History stores the file reference.

```mermaid
flowchart LR
  A[CLI] --> B[Unix socket]
  B --> C[GTK daemon]
  A -->|list| D[SQLite]
  C <--> D
  C <--> E[X11 clipboard]
  C --> F[Tesseract]
  F --> C
  C --> G[XTest]
  G --> H[Target window]
```

[Startup](src/main.rs) and [IPC](src/ipc.rs) feed the [window](src/ui/mod.rs). [Capture](src/clip.rs) checks exclusions, then files, text with optional HTML, images and HTML-only input. [Storage](src/store.rs) uses WAL and soft deletion. [Commands](src/commands.rs) prepare clipboard data and restore selections by ID. [Formatting](src/fmt.rs), [OCR](src/ocr.rs) and [X11](src/x11.rs) prepare the result and target the previous window. [Settings](src/ui/settings.rs) update [configuration](src/config.rs) and [CSS](src/ui/style.rs).

<a name="install"></a>

### Installation and usage

Start in a directory where you keep projects. The following commands work in fish and Bash. Use an X11 session with bspwm, Rust 1.92+ with Cargo, a C compiler, pkg-config and GTK 4.14+. On Arch Linux, install missing packages. The second command is optional for OCR. If you already use rustup, omit the rust package.

```sh
sudo pacman -S --needed base-devel git rust gtk4 sxhkd
sudo pacman -S --needed tesseract tesseract-data-rus tesseract-data-eng
```

```sh
git clone https://github.com/NikitaLozinsky/clipq.git
cd clipq
cargo build --release --locked
./target/release/copyboard show
```

The first launch can keep the terminal busy. Copy a short test string from another window, then run the next commands from a second terminal in the repository. Check that the string appears.

```sh
./target/release/copyboard list -n 3
./target/release/copyboard toggle
```

For the integration examples, install the binary in a directory on your session PATH. Check for an existing launcher before installing.

```sh
cargo install --path . --locked
```

`~/.config/bspwm/bspwmrc`

```sh
copyboard daemon &
```

`~/.config/sxhkd/sxhkdrc`

```sxhkd
super + v
    copyboard toggle

super + ctrl + v
    copyboard settings
```

Reload sxhkd after editing. The daemon applies a one-time floating window rule. Clicks outside the window are detected via XInput2. Hiding on focus loss is off by default. Running show, toggle or settings from a different build can replace the running daemon.

<a name="files"></a>

### File actions and agent workflows

Copy local files in Thunar with **Ctrl+C**. With the daemon running, **Ctrl+V** offers one path per line to Codex Desktop and Antigravity Desktop. In configured terminals such as Ghostty, Copyboard uses **Ctrl+Shift+V** with shell quoting by default. Disable “Файлы в терминал через Ctrl+V” if a terminal editor needs this key. The agent needs access to those paths. Turning off “Вставлять сразу” leaves Ctrl+V to the receiving app. The file list returns about 0.7 seconds after the last paste unless the clipboard changed. Cut operations in Thunar are left alone.

Click a file card to paste the file in a file manager or its path in an agent. For one regular local file, the buttons read its current contents on demand. Text must be UTF-8 up to 1 MiB. Symbolic links are excluded. Other clipboard managers may record the result.

| Input | Buttons |
|---|---|
| Markdown | Source, formatted HTML with plain fallback, or plain text via the context menu |
| Source code, BSL, logs, JSON, CSV and configs | Text or a fenced Markdown block with language |
| PNG | Image or OCR text |
| Other files, directories and groups | Paths or names, one per line |

### Screenshots and terminals

Use **Enter** for a clipboard image, **Shift+Enter** for its path and **Alt+Enter** for a Markdown link. Disable “Картинки в терминал через Ctrl+V” to make Enter send a path instead. For a PNG file, the image button then uses the original path without exporting another file. The image button on a screenshot card can switch from OCR to a link in settings. A group of images is exported as files or paths in copy order. Mixed selections include paths. Dragging can export PNG even if cancelled.

[PNG export](src/ui/export.rs) runs in the background. Copyboard scans the Screenshots folder once per group and verifies matching files byte for byte. If you change the clipboard or leave the target window during preparation, Copyboard cancels the pending paste. Files already written remain on disk.

For Ghostty, bind the physical V key in `~/.config/ghostty/config.ghostty` to keep shortcuts working across layouts.

```ini
keybind = ctrl+key_v=text:\x16
keybind = ctrl+shift+key_v=paste_from_clipboard
```

### Keyboard and CLI reference

Pin the window with the header pin to keep it open between pastes. Focus the destination before choosing a card. The close button unpins and hides the window. The trash button clears unpinned history immediately. The **?** button shows shortcuts.

<details>
<summary>All shortcuts</summary>

| Keys | Action |
|---|---|
| `Super+V` | Toggle the window via sxhkd |
| `Super+Ctrl+V` | Open settings via sxhkd |
| Typing | Search by words and source WM_CLASS |
| `Enter`, click | Paste using the target defaults |
| `Shift+Enter` | Plain text or path to PNG |
| `Alt+Enter` | Markdown link to PNG |
| `Ctrl+Enter`, `right-click` | Paste menu |
| `Alt+1` … `Alt+9` | Paste the numbered visible item |
| `Ctrl+C` | Copy without sending paste keys |
| `↑` `↓`, `PgUp` / `PgDn` | Move between entries |
| `←` `→`, `Ctrl+Tab` | Switch tabs (left and right require an empty search) |
| `Ctrl+click`, `Shift+click`, `Shift+↑ ↓` | Select multiple items |
| `Ctrl+A`, `Ctrl+Space` | Select all or toggle the current item |
| `Enter` with selection | Paste selected items together |
| `Ctrl+E` | Edit text or file paths |
| `Ctrl+H` | Find and replace with regex and case controls |
| `Ctrl+P` | Pin or unpin an item |
| `Del` | Delete unpinned items in selection |
| `Ctrl+Shift+Del` | Clear unpinned history |
| `Ctrl+Z` | Undo the latest deletion or batch edit |
| `Alt+V` | OCR and paste |
| `Ctrl+Alt+V` | OCR and edit, Ctrl+S updates clipboard |
| `Ctrl+,` | Toggle settings |
| `Esc` | Clear selection, then search, then hide |

</details>

Run these examples with an installed binary. Replace 42 with an existing text ID. The daemon must be running for copy and OCR.

```sh
copyboard --help
copyboard list -n 20
copyboard copy 42 -f md-rich
copyboard settings
copyboard hide
```

`copyboard` defaults to `toggle`. Other commands include `show`, `daemon --then show`, `ocr ID`, `clear` and `quit`.

With an updated daemon, `copy` and `ocr` exit with code 0 once the clipboard is ready. On failure, read stderr. If the client reports an older daemon, run `copyboard show` to reload it. Window display commands only acknowledge the request.

Copyboard cancels a pending automatic paste if you change the clipboard or switch to another window. It waits up to one second for the keys to be released.

Only one OCR job runs at a time. The recognition time limit is 45 seconds. Press **Esc** in the history list or close the window to cancel an OCR job started there. CLI jobs run independently of the window.

The client waits 3 seconds for a reply (60 for OCR). A timeout leaves the outcome unknown. Check history before retrying `clear`. If no daemon is listening when the client connects, `clear` permanently deletes unpinned entries.

**Socket protocol for scripts.** Send one UTF-8 line per connection to the daemon socket. The request must fit in 8192 bytes including LF and arrive within 3 seconds. Use `v1 ID COMMAND` with a positive decimal uint64 ID and one of `ping`, `hide`, `copy ITEM FORMAT`, `ocr ITEM` or `clear`. For example, `v1 42 ping` returns `v1 42 accepted` followed by `v1 42 done`. Only the final reply confirms execution. A refusal uses `v1 ID error CODE`. Use a unique ID per clear operation across all clients of a database. Retrying that clear with the same ID is safe even after a restart. Legacy CLI commands lack this guarantee.

The first database open upgrades SQLite to schema 1 in one transaction. Existing IDs stay intact. New IDs increase even after clearing history. IDs deleted before the upgrade and above the largest surviving ID may be reused.

| Format | Output |
|---|---|
| `original` / `plain` | Original or plain text |
| `md-rich` / `md-strip` / `md-raw` | HTML with fallback, stripped text or Markdown source |
| `code` / `oneline` | Fenced code or one line |
| `upper` / `lower` | Uppercase or lowercase |
| `paths` / `names` | File paths or names |
| `image-file` / `image-path` / `image-link` | PNG as a file, path or Markdown link |

### Storage and limits

| Data | Default path |
|---|---|
| Settings | `~/.config/copyboard/config.json` |
| History | `~/.local/share/copyboard/history.db` |
| Pause deadline | `~/.local/share/copyboard/capture.pause` |
| Optional OCR models | `~/.local/share/copyboard/tessdata/` |
| Exported images | `~/Screenshots/` |
| Icon cache | `~/.cache/copyboard/icons/` |
| Daemon socket | `$XDG_RUNTIME_DIR/copyboard.sock` |

Old clipq data and settings migrate if the destination is absent. The daemon skips configured window classes and KDE password hints. Ordinary text can still contain secrets. Search matches case-insensitive substrings anywhere in the text and source application name. Each word in the query must match. Undo a deletion before another deletion or daemon restart. Clearing history leaves the clipboard and exported files intact. Export reuses identical PNGs and creates new ones with mode 0600.

**Pause capture** with **Ⅱ** in the header for 5, 15 or 60 minutes, or until you choose **Продолжить**. The remaining time is visible in the window. Pausing stops clipboard capture and file shortcut interception. Other clipboard managers can still record copies. Search, pasting and explicit actions such as saving an edit or running OCR remain available.

The pause survives daemon restarts. On resume, Copyboard waits for the next clipboard change through XFixes. It skips the current contents even if the timer expired while the daemon was stopped. The deadline file contains no clipboard data.

**Settings recovery**

A missing config starts with defaults. If the file is unreadable or invalid, automatic capture and settings writes stop to protect your exclusions and original file. Fix the file or its permissions and click **Повторить** to reload it, replacing temporary settings. After a write failure the same button retries saving your current changes.

**История на диске** in Settings shows active content, the pinned share and separate SQLite and WAL sizes. The count limit excludes pinned entries. The optional MiB budget includes them and defaults to 0 (off). It counts stored text, HTML, paths, URIs, source names, PNGs and thumbnails. External files stay untouched.

Review the number and size of entries before applying. **Применить и удалить** permanently removes the oldest unpinned entries. **Отмена** discards the draft. SQLite may reuse pages without shrinking the file. Limits are checked when applied and when adding captures, merged items, editor copies or OCR results. If the new entry cannot fit alongside pinned data, the addition rolls back.

Capture limits are 16 MiB for text or URI lists, 4 MiB for HTML and 25 MiB by default for PNG. Thumbnail and OCR checks limit dimensions to 16,384 pixels per side and the pixel budget to 128 MiB. GTK can allocate additional memory. If the clipboard changes while OCR runs on a history image, look for the result in history.

### Build and verification

From the repository root, run the tests and check the CLI. For a desktop check, copy a short Markdown sample and verify both formatted and plain paste. The Rust tests alone do not exercise X11 focus or keyboard layouts.

```sh
cargo test --locked
cargo clippy --locked --all-targets
./target/release/copyboard --help
```

For a live Ghostty check on Arch Linux, run these commands in X11 with Python 3, Xephyr, bspwm, sxhkd, Ghostty, XTest, setxkbmap, xclip, xdotool, xprop and D-Bus installed.

```sh
cargo build --locked
python3 src/tests/ghostty_x11.py
```

The test runs in an isolated X11 session with temporary settings and a separate database. It checks PNG bytes, paths, Markdown links, repeated paste and cancellation on US and RU layouts. Leave the host layout and clipboard unchanged during the run. Exit 77 means the test was skipped. For an optional Codex check, verify the attachment in an unsent draft.

By default Copyboard disables GL and Vulkan when neither `GSK_RENDERER` nor `GDK_DISABLE` is set. Set either variable before launching the daemon to override this.

[Back to top](#top) · [Русский](#русский) · [Change history](https://github.com/NikitaLozinsky/clipq/commits/master/)

## Русский

### Обзор

Copyboard хранит историю на компьютере. Настройте **Super+V**, откройте окно, наберите несколько слов или класс приложения и нажмите **Enter**. Интерфейс на русском языке. Инструкция рассчитана на Linux с X11 и bspwm.

Инструкция описывает [изменения в `master` после v0.5.0](https://github.com/NikitaLozinsky/clipq/compare/v0.5.0...master). Соберите проект из ветки, чтобы получить действия с файлами, паузу записи, лимиты хранения и ускоренное открытие истории. Номер пакета пока остался `0.5.0`.

### Возможности

| Раздел | Что можно сделать |
|---|---|
| История | Искать по словам и источнику, фильтровать по типу, закреплять частые записи. |
| Текст | Вставить Markdown как HTML, убрать оформление, выделить код или сменить регистр. |
| Файлы | Вставить файлы, имена или пути. Перетащить выделение в другое окно. |
| Снимки | Вставить картинку, экспортировать PNG, получить Markdown-ссылку или распознать текст через Tesseract. |
| Выделение | Объединить записи, заменить текст по регулярному выражению и отменить последнюю пакетную правку. |
| Окно | Закрепить окно, настроить шрифты, цвета, фон, прозрачность и кнопки. |
| Агенты | Вставить пути через **Ctrl+V** или выбрать содержимое файла через **Super+V**. |
| Приватность | Кнопкой **Ⅱ** приостановить запись на 5, 15 или 60 минут либо до ручного возобновления. |

**Большая история.** Если записей больше 96, Copyboard создаёт карточки по 32 по мере прокрутки. Поиск проверяет полный текст и источник каждой активной записи. При пустой строке поиска **Ctrl+A** выделяет все записи текущего фильтра, включая ещё не загруженные карточки. При новом копировании выбранная запись остаётся выделенной, пока она есть в истории.

### Пример

Скопируйте в Thunar файл `notes.md` со строкой `**Сборка готова**`. В поле ввода агента **Ctrl+V** вставит локальный путь. Чтобы передать содержимое, нажмите **Super+V**. Кнопка **Исходник** вставит `**Сборка готова**`, а **С оформлением** — **Сборка готова** жирным шрифтом в HTML-редакторе или `Сборка готова` в обычном поле.

<details>
<summary>Меню вставки и выделение</summary>

![Форматы вставки](docs/screenshots/menu.png)

![Выделение нескольких записей](docs/screenshots/multiselect.png)

</details>

### Архитектура

Демон GTK следит за буфером и владеет данными после вставки. Команды окна идут через Unix-сокет. Команда просмотра списка читает SQLite напрямую. [Пауза записи](src/ui/pause.rs) сохраняется при перезапуске. В истории хранится ссылка на файл. [Обработчик файлов](src/file_content.rs) читает содержимое при выборе действия.

```mermaid
flowchart LR
  A[CLI] --> B[Unix-сокет]
  B --> C[Демон GTK]
  A -->|list| D[SQLite]
  C <--> D
  C <--> E[Буфер X11]
  C --> F[Tesseract]
  F --> C
  C --> G[XTest]
  G --> H[Окно назначения]
```

[Запуск](src/main.rs) и [IPC](src/ipc.rs) связаны с [окном](src/ui/mod.rs). [Захват](src/clip.rs) проверяет исключения, затем файлы, текст с возможным HTML, картинки и HTML без текста. [Хранилище](src/store.rs) использует WAL и мягкое удаление. [Команды](src/commands.rs) готовят данные для вставки и сохраняют выделение по ID. [Форматы](src/fmt.rs), [OCR](src/ocr.rs) и [X11](src/x11.rs) готовят результат и возвращают фокус предыдущему окну. [Настройки](src/ui/settings.rs) обновляют [конфигурацию](src/config.rs) и [CSS](src/ui/style.rs).

<a name="setup"></a>

### Установка и использование

Начните в каталоге проектов. Команды подходят для fish и Bash. Нужны сеанс X11 с bspwm, Rust 1.92+ с Cargo, компилятор C, pkg-config и GTK 4.14+. В Arch Linux установите недостающие пакеты. Вторая команда нужна только для OCR. Если используете rustup, исключите rust из команды установки пакетов.

```sh
sudo pacman -S --needed base-devel git rust gtk4 sxhkd
sudo pacman -S --needed tesseract tesseract-data-rus tesseract-data-eng
```

```sh
git clone https://github.com/NikitaLozinsky/clipq.git
cd clipq
cargo build --release --locked
./target/release/copyboard show
```

Первый запуск может занять терминал. Скопируйте короткую тестовую строку из другого окна. В другом терминале из корня проекта выполните команды ниже и найдите строку в списке.

```sh
./target/release/copyboard list -n 3
./target/release/copyboard toggle
```

Для примеров интеграции установите бинарник в каталог из PATH графического сеанса. Перед установкой проверьте, нет ли уже одноимённого скрипта запуска.

```sh
cargo install --path . --locked
```

`~/.config/bspwm/bspwmrc`

```sh
copyboard daemon &
```

`~/.config/sxhkd/sxhkdrc`

```sxhkd
super + v
    copyboard toggle

super + ctrl + v
    copyboard settings
```

Перезагрузите конфигурацию sxhkd. Демон применяет разовое правило плавающего окна. Клики снаружи отслеживаются через XInput2, скрытие при потере фокуса по умолчанию выключено. Запуск show, toggle или settings из другой сборки может заменить работающий демон.

<a name="файлы"></a>

### Файлы и работа с агентами

Нажмите **Super+V** после копирования файла в проводнике. Клик по имени или **Enter** вставляет сам файл, а в терминалах и окнах агентов — путь. Кнопки под именем позволяют вставить содержимое.

| Файл | Действия |
|---|---|
| Markdown | **Исходник** сохраняет разметку. **С оформлением** передаёт HTML и текстовую версию для приложений без HTML. Через ПКМ можно выбрать только текст без разметки. |
| Исходники, включая Rust, Python и 1С, текст, логи, конфиги, JSON, CSV | **Текст** вставляет содержимое. **Блок кода** оборачивает его в Markdown с указанием языка. |
| PNG | **Картинка** вставляет изображение. **Текст** запускает распознавание через Tesseract. |
| Другие форматы, папки и группы | **Путь** и **Имя** вставляют адрес или название. Для нескольких файлов — по одному на строку. |

Copyboard читает текущую версию файла при нажатии кнопки. Для чтения нужен один обычный локальный файл без символьной ссылки. Текст должен быть в UTF-8 размером до 1 МиБ. Для PNG действует лимит из настроек. Результат попадает в системный буфер, его могут сохранить другие менеджеры буфера обмена.

**Прямая вставка**

Скопируйте локальные файлы в Thunar через **Ctrl+C** и нажмите **Ctrl+V** в поле ввода агента. Copyboard должен быть запущен.

- В Codex Desktop и Antigravity Desktop каждый путь вставляется с новой строки. Это ссылка на локальный файл в виде текста. Агенту нужен доступ к этому пути.
- В терминалах, включая Ghostty с Codex CLI и Antigravity CLI, Copyboard отправляет **Ctrl+Shift+V**. По умолчанию пути разделены пробелами и при необходимости заключены в кавычки. Если **Ctrl+V** нужен терминальному редактору, выключите «Файлы в терминал через Ctrl+V» в настройках.
- Если отключить «Вставлять сразу», Ctrl+V обрабатывает само приложение.
- Примерно через 0,7 с после последней вставки Copyboard возвращает список файлов для вставки в проводник, если за это время вы ничего не скопировали. Вырезание в Thunar, обычный текст и снимки из буфера сохраняют штатное поведение.

### Снимки и терминалы

Для картинки из буфера нажмите **Enter**, для пути — **Shift+Enter**, для Markdown-ссылки — **Alt+Enter**. Отключите «Картинки в терминал через Ctrl+V», чтобы Enter передавал путь. В настройках кнопку OCR можно заменить на ссылку. Группа снимков экспортируется файлами или путями в порядке копирования. Смешанное выделение содержит пути. При перетаскивании PNG может сохраниться даже после отмены.

[Экспорт PNG](src/ui/export.rs) работает в фоне. Copyboard просматривает каталог Screenshots один раз на группу и побайтно сверяет совпадения. При смене буфера или потере фокуса во время подготовки вставка отменяется. Уже сохранённые файлы остаются на диске.

Если отключить «Картинки в терминал через Ctrl+V», кнопка «Картинка» у PNG-файла вставит в терминал исходный путь без создания копии.

В Ghostty закрепите физическую клавишу V в `~/.config/ghostty/config.ghostty`, чтобы сочетания работали на разных раскладках.

```ini
keybind = ctrl+key_v=text:\x16
keybind = ctrl+shift+key_v=paste_from_clipboard
```

### Клавиши и команды CLI

Булавка в шапке оставляет окно открытым между вставками. Перед выбором карточки переключитесь в окно назначения. Крестик снимает закрепление и скрывает окно. Корзина сразу очищает незакреплённые записи. Кнопка **?** показывает сочетания клавиш.

<details>
<summary>Все сочетания клавиш</summary>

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
| `Ctrl+C` | Положить в буфер обмена без автовставки |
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
| `Ctrl+Z` | Отменить последнее удаление или пакетную правку |
| `Alt+V` | Распознать текст с картинки (Tesseract OCR) и вставить |
| `Ctrl+Alt+V` | Распознать текст с картинки, положить в буфер и открыть правку (`Ctrl+S` обновляет запись и буфер) |
| `Ctrl+,` | Открыть / закрыть настройки |
| `Esc` | Поэтапно: снять выделение → очистить поиск → закрыть окно |

</details>

Примеры рассчитаны на установленную программу. Замените 42 на ID существующего текста. Для копирования и OCR нужен работающий демон.

```sh
copyboard --help
copyboard list -n 20
copyboard copy 42 -f md-rich
copyboard settings
copyboard hide
```

По умолчанию `copyboard` выполняет `toggle`. Также доступны `show`, `daemon --then show`, `ocr ID`, `clear` и `quit`.

С обновлённым демоном `copy` и `ocr` возвращают код 0, когда результат уже в буфере. При ошибке причина выводится в stderr. Если клиент сообщил о старом демоне, обновите его командой `copyboard show`. Команды показа окна подтверждают только приём запроса.

Если во время ожидания автовставки вы скопируете новые данные или переключитесь в другое окно, Copyboard отменит вставку. На отпускание клавиш отводится до одной секунды.

Одновременно выполняется одно распознавание. Лимит для OCR — 45 секунд. Чтобы отменить распознавание, запущенное из истории, нажмите **Esc** в списке или закройте окно. Закрытие окна не прерывает OCR, запущенный из CLI.

Клиент ждёт ответа 3 секунды, для OCR — 60 секунд. После тайм-аута результат неизвестен. Проверьте историю перед повтором `clear`. Если при подключении нет запущенного демона, `clear` безвозвратно удаляет незакреплённые записи.

**Протокол сокета для скриптов.** Передайте за 3 секунды одну строку UTF-8 на соединение, до 8192 байт вместе с LF. Формат — `v1 ID COMMAND`. ID — положительное десятичное число uint64. Доступны `ping`, `hide`, `copy ITEM FORMAT`, `ocr ITEM` и `clear`. Например, на `v1 42 ping` придёт `v1 42 accepted`, затем `v1 42 done`. Только второй ответ подтверждает выполнение. Отказ имеет вид `v1 ID error CODE`. Для каждой новой очистки выбирайте уникальный ID среди всех клиентов базы. Повтор той же очистки с прежним ID безопасен даже после перезапуска. Обычная команда CLI такой гарантии не даёт.

При первом открытии Copyboard переводит базу на схему 1 в одной транзакции. Номера записей сохраняются. Новые ID растут даже после очистки. Номера, удалённые до обновления и превышающие наибольший сохранившийся ID, могут встретиться снова.

| Формат | Результат |
|---|---|
| `original` / `plain` | Оригинал или обычный текст |
| `md-rich` / `md-strip` / `md-raw` | HTML с текстовой версией, текст без разметки или исходный Markdown |
| `code` / `oneline` | Блок кода или одна строка |
| `upper` / `lower` | Верхний или нижний регистр |
| `paths` / `names` | Пути или имена файлов |
| `image-file` / `image-path` / `image-link` | PNG как файл, путь или Markdown-ссылка |

### Данные и ограничения

| Данные | Стандартный путь |
|---|---|
| Настройки | `~/.config/copyboard/config.json` |
| База истории (SQLite) | `~/.local/share/copyboard/history.db` |
| Срок паузы | `~/.local/share/copyboard/capture.pause` |
| Пользовательские модели OCR | `~/.local/share/copyboard/tessdata/` |
| Экспортированные PNG | `~/Screenshots/` |
| Кэш SVG-иконок | `~/.cache/copyboard/icons/` |
| IPC-сокет демона | `$XDG_RUNTIME_DIR/copyboard.sock` |

Каталоги настроек и данных clipq переносятся, если новых ещё нет. Демон пропускает исключённые классы окон и копии с меткой пароля KDE. Обычный текст всё равно может содержать секреты. Поиск без учёта регистра находит подстроки по всему тексту и названию приложения. Каждое слово запроса должно встретиться в записи или её источнике. Отменить удаление можно до следующего удаления или перезапуска. Очистка оставляет системный буфер и экспортированные файлы. Экспорт повторно использует одинаковые PNG и создаёт новые с правами 0600.

**Приостановить запись** можно через **Ⅱ** в шапке на 5, 15 или 60 минут либо до нажатия **Продолжить**. В окне видно оставшееся время. На паузе Copyboard не захватывает буфер и не перехватывает Ctrl+V для файлов. Другие менеджеры буфера могут продолжать запись. Поиск, вставка и явные действия вроде сохранения правки или запуска OCR остаются доступны.

Пауза сохраняется после перезапуска демона. После возобновления Copyboard ждёт следующей смены буфера через XFixes. Текущее содержимое пропускается, даже если таймер истёк при выключенном демоне. Файл срока паузы не содержит данных буфера.

**Восстановление настроек**

При первом запуске без файла используются стандартные значения. Если config.json не читается или повреждён, автоматический захват и автосохранение отключаются, чтобы сохранить исходный файл и не пропустить исключения. Исправьте файл или права доступа и нажмите **Повторить**. Настройки из файла заменят временные. При ошибке записи та же кнопка повторно сохранит текущие изменения.

В настройках **История на диске** показывает размер активных данных и долю закреплённых записей. Размеры базы SQLite и журнала WAL указаны отдельно. Закреплённые записи не входят в лимит количества, но занимают часть лимита в МиБ. По умолчанию он выключен (0). Учитываются текст, HTML, пути, URI, источники, PNG и миниатюры. Внешние файлы остаются на месте.

Перед применением проверьте число и объём удаляемых записей. **Применить и удалить** безвозвратно удаляет самые старые незакреплённые записи. **Отмена** сбрасывает изменения. SQLite может использовать освободившиеся страницы повторно без уменьшения файла. Лимиты проверяются при применении, захвате, объединении, сохранении копии из редактора и добавлении результата OCR. Если новая запись вместе с закреплёнными не помещается, добавление отменяется.

Лимиты захвата составляют 16 МиБ для текста и списков URI, 4 МиБ для HTML и по умолчанию 25 МиБ для PNG. Для миниатюр и OCR проверяются размеры до 16 384 пикселей на сторону и объём пикселей до 128 МиБ. GTK может выделить дополнительную память. Если во время OCR снимка из истории буфер изменился, ищите результат в истории.

### Сборка и проверка

Из корня проекта запустите тесты и проверьте CLI. В графическом сеансе скопируйте короткий пример Markdown и проверьте оформленную и обычную вставку. Тесты Rust сами по себе не проверяют фокус X11 и раскладки.

```sh
cargo test --locked
cargo clippy --locked --all-targets
./target/release/copyboard --help
```

Для проверки Ghostty в X11 на Arch Linux нужны Python 3, Xephyr, bspwm, sxhkd, Ghostty, XTest, setxkbmap, xclip, xdotool, xprop и D-Bus.

```sh
cargo build --locked
python3 src/tests/ghostty_x11.py
```

Тест запустит отдельный сеанс X11 со временными настройками и базой. На раскладках US и RU он сверит байты PNG, путь, Markdown-ссылку, повторную вставку и отмену. До завершения не меняйте раскладку и буфер основной сессии. Код 77 означает пропуск с пояснением. При желании проверьте вложение в черновике Codex без отправки сообщения.

По умолчанию Copyboard отключает GL и Vulkan, если не заданы `GSK_RENDERER` и `GDK_DISABLE`. Для выбора режима задайте одну из переменных до запуска демона.

[Наверх](#top) · [English](#english) · [История изменений](https://github.com/NikitaLozinsky/clipq/commits/master/)
