"""Instrument a disposable copy of Copyboard. Run from the checkout root."""

import pathlib, shutil, subprocess, sys

root = pathlib.Path(sys.argv[1])
root.mkdir()
for name in ["src", "icons"]:
    shutil.copytree(name, root / name)
for name in ["Cargo.lock", "Cargo.toml"]:
    shutil.copy(name, root)
with (root / "Cargo.toml").open("a") as f:
    f.write('\n[[bin]]\nname="cbbench"\npath="src/main.rs"\n')
ui = root / "src/ui/mod.rs"
s = ui.read_text()


def patch(a, b):
    global s
    assert s.count(a) == 1, a
    s = s.replace(a, b)


patch(
    "        let keep = self.selected_id();",
    "        let timer=Instant::now();\n        let keep = self.selected_id();",
)
patch(
    "        self.textures.borrow_mut().retain",
    '        eprintln!("db {}",timer.elapsed().as_micros());\n        self.textures.borrow_mut().retain',
)
a = (
    s.index("    fn append_until(")
    if "    fn append_until(" in s
    else s.index("    fn build_row(")
)
i = s.rindex("    }", 0, a)
s = s[:i] + """        eprintln!("refresh {}",timer.elapsed().as_micros());
""" + s[i:]
patch(
    "        let img = clip::decode_png",
    "        let timer=Instant::now();\n        let img = clip::decode_png",
)
patch(
    "        Some(tex)\n",
    '        eprintln!("texture {}",timer.elapsed().as_micros());\n        Some(tex)\n',
)
patch(
    "        self.search.connect_search_changed(move |entry| {",
    "        self.search.connect_search_changed(move |entry| {\n            let t=Instant::now();",
)
patch(
    "            ui.on_filter_changed();\n        });",
    '            ui.on_filter_changed();\n            eprintln!("search {}",t.elapsed().as_micros());\n        });',
)
patch(
    "        self.search.grab_focus();\n        // своя",
    """        self.search.grab_focus();
        let clock = self.win.frame_clock().unwrap();
        let tag=Cell::new(None);
        let tag=Rc::new(tag);
        let tag2=tag.clone();
        tag.set(Some(clock.connect_after_paint(move |c| {
            eprintln!("paint");
            c.disconnect(tag2.take().unwrap());
        })));
        // своя""",
)
ui.write_text(s)
subprocess.run(
    [
        "cargo",
        "build",
        "--release",
        "--locked",
        "--bin",
        "cbbench",
        "--target-dir",
        str(pathlib.Path("target").resolve()),
    ],
    cwd=root,
    check=True,
)
shutil.copy("target/release/cbbench", root)
