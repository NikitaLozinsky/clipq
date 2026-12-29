"""Small GTK comparison, run inside the disposable benchmark display."""

import os, statistics, time, gi

assert os.environ.get("COPYBOARD_TEST_DISPLAY") == os.environ["DISPLAY"]
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk, Gdk, GLib

Gtk.init()


def flush():
    c = GLib.MainContext.default()
    end = time.monotonic() + 0.06
    while time.monotonic() < end:
        c.iteration(False)
        time.sleep(0.001)


def card(text):
    b = Gtk.Box()
    b.append(Gtk.Label(label=text))
    b.append(Gtk.Button(label="Paste"))
    return b


for view in ("ListView", "ListBox"):
    w = Gtk.Window(default_width=640, default_height=800)
    scroll = Gtk.ScrolledWindow()
    w.set_child(scroll)
    strings = [str(i) for i in range(5000)]
    start = time.perf_counter()
    if view == "ListView":
        model = Gtk.StringList.new(strings)
        factory = Gtk.SignalListItemFactory()

        def bind(f, i):
            i.get_child().get_first_child().set_text(i.get_item().get_string())

        factory.connect("setup", lambda f, i: i.set_child(card("")))
        factory.connect("bind", bind)
        widget = Gtk.ListView(model=Gtk.SingleSelection(model=model), factory=factory)
    else:
        widget = Gtk.ListBox()
        for s in strings[:32]:
            widget.append(card(s))
    scroll.set_child(widget)
    w.present()
    setup = (time.perf_counter() - start) * 1000
    flush()
    samples = []
    for i in range(21):
        start = time.perf_counter()
        if view == "ListView":
            model.splice(0, 0, [str(i)])
        else:
            widget.remove(widget.get_last_child())
            widget.prepend(card(str(i)))
        samples.append((time.perf_counter() - start) * 1000)
        flush()
    print(view, "setup ms", setup, "prepend median ms", statistics.median(samples[1:]))
    w.destroy()
for limit in (None, 8 * 1024**2):
    cache = {}
    for i in range(1000):
        data = GLib.Bytes.new(bytes([i % 256]) * 64000)
        tex = Gdk.MemoryTexture.new(160, 100, Gdk.MemoryFormat.R8G8B8A8, data, 640)
        if limit and (len(cache) + 1) * 64000 > limit:
            cache.pop(next(iter(cache)))
        cache[i] = tex
    print(
        "textures",
        len(cache),
        "bytes",
        sum(t.get_width() * t.get_height() * 4 for t in cache.values()),
    )
