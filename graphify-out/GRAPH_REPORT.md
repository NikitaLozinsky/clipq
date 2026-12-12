# Graph Report - clipq  (2026-12-12)

## Corpus Check
- 13 files · ~20,274 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 3 file(s) not represented in the graph (top: .xml 2, (none) 1)

## Summary
- 421 nodes · 826 edges · 24 communities (16 shown, 8 thin omitted)
- Extraction: 99% EXTRACTED · 1% INFERRED · 0% AMBIGUOUS · INFERRED: 11 edges (avg confidence: 0.82)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `0c2ded1a`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- Ui
- Store
- mod.rs
- fmt.rs
- ipc.rs
- x11.rs
- ocr.rs
- settings.rs
- PasteFmt
- Config
- config.rs
- ocr.rs
- KindStyle
- Position
- ColumnLayout
- IconPos
- row
- copyboard
- clip.rs

## God Nodes (most connected - your core abstractions)
1. `Ui` - 104 edges
2. `Config` - 26 edges
3. `PasteFmt` - 25 edges
4. `Store` - 19 edges
5. `EditOp` - 17 edges
6. `X` - 16 edges
7. `Item` - 13 edges
8. `build()` - 13 edges
9. `Cmd` - 12 edges
10. `KindStyle` - 11 edges

## Surprising Connections (you probably didn't know these)
- `choice()` --calls--> `label()`  [INFERRED]
  src/ui/settings.rs → src/ui/mod.rs
- `Ui` --references--> `Config`  [EXTRACTED]
  src/ui/mod.rs → src/config.rs
- `Ui` --references--> `Item`  [EXTRACTED]
  src/ui/mod.rs → src/store.rs
- `Ui` --references--> `Store`  [EXTRACTED]
  src/ui/mod.rs → src/store.rs
- `Ui` --references--> `X`  [EXTRACTED]
  src/ui/mod.rs → src/x11.rs

## Import Cycles
- None detected.

## Communities (24 total, 8 thin omitted)

### Community 0 - "Ui"
Cohesion: 0.07
Nodes (5): Edit, Ui, Undo, Delete, Edit

### Community 1 - "Store"
Cohesion: 0.07
Nodes (13): content_hash(), Item, Kind, Files, Image, Text, NewItem, Files (+5 more)

### Community 2 - "mod.rs"
Cohesion: 0.06
Nodes (21): ago(), Filter, All, Files, Images, Pinned, Text, FILTERS (+13 more)

### Community 3 - "fmt.rs"
Cohesion: 0.08
Nodes (23): capitalize_words(), EditOp, .ALL, Capitalize, Lower, OneLine, RemoveEmptyLines, SortLines (+15 more)

### Community 4 - "ipc.rs"
Cohesion: 0.10
Nodes (19): listen(), send(), socket_path(), Cli, Cmd, Clear, Copy, Daemon (+11 more)

### Community 5 - "x11.rs"
Cohesion: 0.10
Nodes (6): Click, KEY_PRESS, KEY_RELEASE, paste_into(), watch_clicks(), X

### Community 6 - "ocr.rs"
Cohesion: 0.12
Nodes (17): Copyboard, Архитектура, Возможности, Горячие клавиши и управление, Жизненный цикл вызова (`Super+V`) и автовставки, Интеграция с `bspwm` и `sxhkd`, Исходный код, Команды CLI (+9 more)

### Community 7 - "settings.rs"
Cohesion: 0.20
Nodes (15): Apply, List, Nothing, Style, Wallpaper, build(), changed(), choice() (+7 more)

### Community 9 - "PasteFmt"
Cohesion: 0.11
Nodes (15): PasteFmt, CodeBlock, ImageFile, ImageLink, ImagePath, Lower, MdRaw, MdRich (+7 more)

### Community 11 - "config.rs"
Cohesion: 0.22
Nodes (4): Place, Column, Hidden, Hover

### Community 12 - "ocr.rs"
Cohesion: 0.10
Nodes (12): has_langs(), prepare(), recognize(), SYSTEM_TESSDATA, tidy(), user_tessdata(), css(), LAVENDER (+4 more)

### Community 13 - "KindStyle"
Cohesion: 0.25
Nodes (7): KindStyle, .ALL, Icon, None, Stripe, StripeIcon, Tile

### Community 14 - "Position"
Cohesion: 0.29
Nodes (6): Position, .ALL, Center, Cursor, Last, Top

### Community 15 - "ColumnLayout"
Cohesion: 0.40
Nodes (4): ColumnLayout, .ALL, Horizontal, Vertical

### Community 16 - "IconPos"
Cohesion: 0.40
Nodes (4): IconPos, .ALL, Meta, Top

### Community 19 - "clip.rs"
Cohesion: 0.13
Nodes (15): Captured, Files, Image, Text, decode(), MAX_HTML, parse_uris(), provider_files() (+7 more)

## Knowledge Gaps
- **71 isolated node(s):** `All`, `Text`, `Images`, `Files`, `Pinned` (+66 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 197 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **8 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Ui` connect `Ui` to `Store`, `mod.rs`, `x11.rs`, `settings.rs`, `Config`?**
  _High betweenness centrality (0.385) - this node is a cross-community bridge._
- **What connects `All`, `Text`, `Images` to the rest of the system?**
  _71 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Ui` be split into smaller, more focused modules?**
  _Cohesion score 0.0711484593837535 - nodes in this community are weakly interconnected._
- **Why does `Config` connect `Config` to `Ui`, `mod.rs`, `settings.rs`, `config.rs`, `ocr.rs`, `KindStyle`, `Position`, `ColumnLayout`, `IconPos`?**
  _High betweenness centrality (0.097) - this node is a cross-community bridge._
- **Should `Store` be split into smaller, more focused modules?**
  _Cohesion score 0.06956521739130435 - nodes in this community are weakly interconnected._
- **Why does `PasteFmt` connect `PasteFmt` to `Ui`, `Store`, `mod.rs`, `fmt.rs`?**
  _High betweenness centrality (0.092) - this node is a cross-community bridge._
- **Should `mod.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.06258890469416785 - nodes in this community are weakly interconnected._