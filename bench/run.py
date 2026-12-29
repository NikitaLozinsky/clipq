"""Run one benchmark inside an unmapped Xephyr window."""

import ctypes as c
import os
import pathlib
import subprocess as sp
import sys
import tempfile
import select

x = c.CDLL("libX11.so.6")
x.XOpenDisplay.restype = c.c_void_p
parent = c.c_void_p(x.XOpenDisplay(None))
if not parent:
    sys.exit("X11 parent unavailable")
window = x.XDefaultRootWindow(parent)
for _ in range(2):
    window = x.XCreateSimpleWindow(parent, window, 0, 0, 1440, 900, 0, 0, 0)
x.XSync(parent, 0)
with tempfile.TemporaryDirectory() as tmp:
    rd, wr = os.pipe()
    xephyr = sp.Popen(
        [
            "Xephyr",
            "-displayfd",
            str(wr),
            "-noreset",
            "-nolisten",
            "tcp",
            "-parent",
            str(window),
            "-no-host-grab",
        ],
        pass_fds=(wr,),
    )
    os.close(wr)
    try:
        with os.fdopen(rd) as pipe:
            if not select.select([pipe], [], [], 6)[0]:
                sys.exit("Xephyr timeout")
            number = pipe.readline().strip()
        if not number.isdigit():
            sys.exit("Xephyr failed")
        display = ":" + number
        env = dict(
            HOME=tmp,
            XDG_RUNTIME_DIR=tmp,
            PATH="/usr/bin:/bin",
            LANG="C.UTF-8",
            GDK_BACKEND="x11",
            GTK_A11Y="none",
            GSK_RENDERER="cairo",
            DISPLAY=display,
            COPYBOARD_TEST_DISPLAY=display,
        )
        script = "history.py" if sys.argv[1:] else "widgets.py"
        sp.run(
            [
                "dbus-run-session",
                "--",
                "python",
                pathlib.Path(__file__).with_name(script),
                *sys.argv[1:],
            ],
            env=env,
            check=True,
            timeout=600,
        )
    finally:
        xephyr.terminate()
        xephyr.wait()
