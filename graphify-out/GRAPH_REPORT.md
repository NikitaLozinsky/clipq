# Graph Report - clipq  (2026-12-13)

## Corpus Check
- cluster-only mode — file stats not available

## Summary
- 555 nodes · 1094 edges · 35 communities (31 shown, 4 thin omitted)
- Extraction: 99% EXTRACTED · 1% INFERRED · 0% AMBIGUOUS · INFERRED: 16 edges (avg confidence: 0.81)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `c94ff4b6`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- Ui
- clip.rs
- main.rs
- store.rs
- mod.rs
- fmt.rs
- x11.rs
- ocr.rs
- settings.rs
- Copyboard
- PasteFmt
- CB-003 · Сделать массовые изменения и отмену атомарными
- Config
- config.rs
- KindStyle
- .new
- Copyboard — заметки для работы над проектом
- Position
- CB-005 · Не вставлять запоздалый результат OCR в другое окно
- CB-008 · Воспроизводить вставку в Ghostty на двух раскладках
- CB-016 · Закрепление окна, перенос и групповая вставка
- ColumnLayout
- IconPos
- CB-006 · Собрать правила вставки в одном месте
- CB-007 · Вставлять текст, файлы и снимки одним сообщением агенту
- CB-009 · Измерить скорость открытия и поиска на большой истории
- CB-010 · Загружать историю по мере просмотра
- CB-015 · Искать скриншоты по уже распознанному тексту
- row
- copyboard
- Filter
- CB-001 · Сохранить возможность отмены после просмотра истории
- CB-002 · Сохранить правки и файлы при ошибке записи
- CB-014 · Приостанавливать запись истории на время работы с секретами

## God Nodes (most connected - your core abstractions)
1. `Ui` - 107 edges
2. `Config` - 26 edges
3. `PasteFmt` - 25 edges
4. `Store` - 22 edges
5. `EditOp` - 17 edges
6. `X` - 16 edges
7. `Item` - 16 edges
8. `build()` - 14 edges
9. `Cmd` - 12 edges
10. `KindStyle` - 11 edges

## Surprising Connections (you probably didn't know these)
- `transfer()` --references--> `Item`  [INFERRED]
  src/clip.rs → src/store.rs
- `transfer()` --calls--> `uri_to_path()`  [INFERRED]
  src/clip.rs → src/store.rs
- `choice()` --calls--> `label()`  [INFERRED]
  src/ui/settings.rs → src/ui/mod.rs
- `provider_text()` --calls--> `html_document()`  [EXTRACTED]
  src/clip.rs → src/fmt.rs
- `Ui` --references--> `Config`  [EXTRACTED]
  src/ui/mod.rs → src/config.rs

## Import Cycles
- None detected.

## Communities (35 total, 4 thin omitted)

### Community 0 - "Ui"
Cohesion: 0.06
Nodes (10): Item, icon_button(), Ocr, Copy, Edit, Paste, Ui, Undo (+2 more)

### Community 1 - "clip.rs"
Cohesion: 0.08
Nodes (31): bounded_capture(), Captured, Files, Image, Text, check_size(), decode(), decode_png() (+23 more)

### Community 2 - "main.rs"
Cohesion: 0.05
Nodes (29): listen(), send(), socket_path(), Cli, Cmd, Clear, Copy, Daemon (+21 more)

### Community 3 - "store.rs"
Cohesion: 0.10
Nodes (14): batches_roll_back_on_second_row(), content_hash(), list_preserves_undo(), NewItem, Files, Image, Text, now() (+6 more)

### Community 4 - "mod.rs"
Cohesion: 0.17
Nodes (5): ICONS, parse_target(), screenshot(), screenshot_reuses_only_identical_files(), SHORTCUTS

### Community 5 - "fmt.rs"
Cohesion: 0.08
Nodes (24): capitalize_words(), EditOp, .ALL, Capitalize, Lower, OneLine, RemoveEmptyLines, SortLines (+16 more)

### Community 6 - "x11.rs"
Cohesion: 0.10
Nodes (9): Click, DesktopEvent, Click, Focus, KEY_PRESS, KEY_RELEASE, paste_into(), watch_desktop() (+1 more)

### Community 7 - "ocr.rs"
Cohesion: 0.12
Nodes (11): has_langs(), recognize(), SYSTEM_TESSDATA, tidy(), user_tessdata(), CB-004 · Ограничить расход памяти при чтении буфера, Зачем, Как сделать (+3 more)

### Community 8 - "settings.rs"
Cohesion: 0.20
Nodes (15): Apply, List, Nothing, Style, Wallpaper, build(), changed(), choice() (+7 more)

### Community 9 - "Copyboard"
Cohesion: 0.11
Nodes (19): Copyboard, Архитектура, Возможности, Горячие клавиши и управление, Жизненный цикл вызова (`Super+V`) и автовставки, Интеграция с `bspwm` и `sxhkd`, Исходный код, Как вести очередь (+11 more)

### Community 10 - "PasteFmt"
Cohesion: 0.08
Nodes (19): PasteFmt, CodeBlock, ImageFile, ImageLink, ImagePath, Lower, MdRaw, MdRich (+11 more)

### Community 11 - "CB-003 · Сделать массовые изменения и отмену атомарными"
Cohesion: 0.15
Nodes (11): CB-003 · Сделать массовые изменения и отмену атомарными, Зачем, Как сделать, Критерии готовности, Результат, Что увидит пользователь, CB-011 · Показывать размер истории и ограничивать её объём на диске, Зачем (+3 more)

### Community 13 - "config.rs"
Cohesion: 0.22
Nodes (4): Place, Column, Hidden, Hover

### Community 15 - "KindStyle"
Cohesion: 0.25
Nodes (7): KindStyle, .ALL, Icon, None, Stripe, StripeIcon, Tile

### Community 16 - ".new"
Cohesion: 0.12
Nodes (9): help_popover(), install_icons(), label(), css(), LAVENDER, mix(), RED, rgb() (+1 more)

### Community 17 - "Copyboard — заметки для работы над проектом"
Cohesion: 0.29
Nodes (6): Copyboard — заметки для работы над проектом, Грабли, Запуск и проверка, Имена, Очередь работ, Устройство

### Community 18 - "Position"
Cohesion: 0.29
Nodes (6): Position, .ALL, Center, Cursor, Last, Top

### Community 19 - "CB-005 · Не вставлять запоздалый результат OCR в другое окно"
Cohesion: 0.33
Nodes (6): CB-005 · Не вставлять запоздалый результат OCR в другое окно, Зачем, Как сделать, Критерии готовности, Результат, Что увидит пользователь

### Community 20 - "CB-008 · Воспроизводить вставку в Ghostty на двух раскладках"
Cohesion: 0.33
Nodes (5): CB-008 · Воспроизводить вставку в Ghostty на двух раскладках, Зачем, Как сделать, Критерии готовности, Что увидит пользователь

### Community 21 - "CB-016 · Закрепление окна, перенос и групповая вставка"
Cohesion: 0.33
Nodes (6): CB-016 · Закрепление окна, перенос и групповая вставка, Зачем, Как сделать, Критерии готовности, Результат, Что увидит пользователь

### Community 22 - "ColumnLayout"
Cohesion: 0.40
Nodes (4): ColumnLayout, .ALL, Horizontal, Vertical

### Community 23 - "IconPos"
Cohesion: 0.40
Nodes (4): IconPos, .ALL, Meta, Top

### Community 24 - "CB-006 · Собрать правила вставки в одном месте"
Cohesion: 0.40
Nodes (5): CB-006 · Собрать правила вставки в одном месте, Зачем, Как сделать, Критерии готовности, Что увидит пользователь

### Community 25 - "CB-007 · Вставлять текст, файлы и снимки одним сообщением агенту"
Cohesion: 0.40
Nodes (5): CB-007 · Вставлять текст, файлы и снимки одним сообщением агенту, Зачем, Как сделать, Критерии готовности, Что увидит пользователь

### Community 26 - "CB-009 · Измерить скорость открытия и поиска на большой истории"
Cohesion: 0.40
Nodes (5): CB-009 · Измерить скорость открытия и поиска на большой истории, Зачем, Как сделать, Критерии готовности, Что увидит пользователь

### Community 27 - "CB-010 · Загружать историю по мере просмотра"
Cohesion: 0.40
Nodes (5): CB-010 · Загружать историю по мере просмотра, Зачем, Как сделать, Критерии готовности, Что увидит пользователь

### Community 28 - "CB-015 · Искать скриншоты по уже распознанному тексту"
Cohesion: 0.40
Nodes (5): CB-015 · Искать скриншоты по уже распознанному тексту, Зачем, Как сделать, Критерии готовности, Что увидит пользователь

### Community 31 - "Filter"
Cohesion: 0.29
Nodes (7): Filter, All, Files, Images, Pinned, Text, FILTERS

### Community 32 - "CB-001 · Сохранить возможность отмены после просмотра истории"
Cohesion: 0.29
Nodes (6): CB-001 · Сохранить возможность отмены после просмотра истории, Зачем, Как сделать, Критерии готовности, Результат, Что увидит пользователь

### Community 33 - "CB-002 · Сохранить правки и файлы при ошибке записи"
Cohesion: 0.29
Nodes (6): CB-002 · Сохранить правки и файлы при ошибке записи, Зачем, Как сделать, Критерии готовности, Результат, Что увидит пользователь

### Community 34 - "CB-014 · Приостанавливать запись истории на время работы с секретами"
Cohesion: 0.33
Nodes (5): CB-014 · Приостанавливать запись истории на время работы с секретами, Зачем, Как сделать, Критерии готовности, Что увидит пользователь

## Knowledge Gaps
- **71 isolated node(s):** `Copy`, `Paste`, `Edit`, `Files`, `Image` (+66 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 266 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **4 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Ui` connect `Ui` to `clip.rs`, `main.rs`, `store.rs`, `mod.rs`, `x11.rs`, `settings.rs`, `Config`, `.new`, `Filter`?**
  _High betweenness centrality (0.299) - this node is a cross-community bridge._
- **What connects `Copy`, `Paste`, `Edit` to the rest of the system?**
  _71 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Ui` be split into smaller, more focused modules?**
  _Cohesion score 0.06405375139977604 - nodes in this community are weakly interconnected._
- **Why does `PasteFmt` connect `PasteFmt` to `Ui`, `clip.rs`, `mod.rs`, `fmt.rs`?**
  _High betweenness centrality (0.069) - this node is a cross-community bridge._
- **Should `clip.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.07665505226480836 - nodes in this community are weakly interconnected._
- **Why does `Config` connect `Config` to `Ui`, `mod.rs`, `settings.rs`, `config.rs`, `KindStyle`, `.new`, `Position`, `ColumnLayout`, `IconPos`?**
  _High betweenness centrality (0.066) - this node is a cross-community bridge._
- **Should `main.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.05365402405180388 - nodes in this community are weakly interconnected._