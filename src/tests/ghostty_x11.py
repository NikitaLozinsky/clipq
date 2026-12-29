"""Live Copyboard regression in a private, unmapped Xephyr display (Linux)."""
import ctypes as c
import os
from pathlib import Path
import select
import shlex
import shutil
import signal
import struct
import subprocess as sp
import sys
import tempfile
import time
import zlib

EXE = Path(__file__).resolve().parents[2] / "target/debug/copyboard"
V, ENTER, CTRL, SHIFT, ALT, SUPER = 55, 36, 37, 50, 64, 133


def skip(reason):
    print(f"SKIP: {reason}", file=sys.stderr)
    sys.exit(77)


def wait(check, message, timeout=4):
    end = time.monotonic() + timeout
    while not check():
        if time.monotonic() >= end:
            raise RuntimeError(message)
        time.sleep(.025)


def group(display):
    state = c.create_string_buffer(64)
    if x.XkbGetState(display, 0x100, state):
        raise RuntimeError("XkbGetState failed")
    return state.raw[0]


def host_state(display):
    owner = x.XGetSelectionOwner(display, x.XInternAtom(display, b"CLIPBOARD", 0))
    files = []
    for var, base, name in [("XDG_CONFIG_HOME", ".config", "config.json"),
                            ("XDG_DATA_HOME", ".local/share", "history.db")]:
        path = Path(os.getenv(var) or Path.home() / base) / "copyboard" / name
        for f in (path, Path(str(path) + "-wal")):
            files.append(f.stat().st_mtime_ns if f.exists() else None)
    return group(display), owner, files


def fixture():
    def chunk(tag, body):
        return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body))
    header = struct.pack(">IIBBBBB", 4, 4, 8, 2, 0, 0, 0)
    pixels = (b"\0" + b"\x51\x82\xf0" * 4) * 4
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))


def run(*args):
    return sp.check_output(args, timeout=4, stderr=sp.DEVNULL)


def put(mime, data):
    sp.run(["xclip", "-sel", "c", "-t", mime, "-i"], input=data, timeout=3,
           stdout=sp.DEVNULL, stderr=sp.DEVNULL, check=True)
    time.sleep(.28)


def get(mime):
    return run("xclip", "-sel", "c", "-o", "-t", mime)


def active():
    try:
        return run("xdotool", "getactivewindow").strip().decode()
    except sp.CalledProcessError:
        return ""


def exercise(home, display, launch):
    def press(code, down):
        if not xt.XTestFakeKeyEvent(display, code, down, 0):
            raise RuntimeError("XTest failed")
        x.XSync(display, 0)

    def chord(*codes):
        for code in codes:
            press(code, True)
        time.sleep(.018)
        for code in reversed(codes):
            press(code, False)

    def terminal(name):
        path = home / name
        launch("ghostty", "--gtk-single-instance=false", "-e", "sh", "-c",
               'stty raw -echo && exec cat > "$HOME/' + name + '"')
        wait(lambda: path.exists() and active(), "Ghostty did not open", 8)
        return active(), path

    cfg = home / "config/ghostty"
    cfg.mkdir(parents=True)
    (cfg / "config.ghostty").write_text(
        "keybind = ctrl+key_v=text:\\x16\nkeybind = ctrl+shift+key_v=paste_from_clipboard\n")
    hotkeys = home / "sxhkdrc"
    hotkeys.write_text("super + v\n    " + shlex.quote(str(EXE)) + " toggle\n")
    run("setxkbmap", "-layout", "us,ru", "-option", "")
    launch("bspwm", "-c", "/dev/null")
    time.sleep(.3)
    launch("sxhkd", "-c", hotkeys)
    launch(EXE, "daemon")
    wait(lambda: (home / "copyboard.sock").exists(), "daemon socket missing")
    other, guard = terminal("other")
    target, received = terminal("receiver")
    if target == other:
        raise RuntimeError("Ghostty windows must be distinct")
    png = fixture()
    file = home / "тест 1.md"
    file.write_text("sample")

    def history():
        chord(SUPER, V)
        wait(lambda: (w := active()) and b'copyboard' in run("xprop", "-id", w, "WM_CLASS"),
             "Super+V did not open Copyboard")
        time.sleep(.16)

    print("Layout | Action | Result", flush=True)
    for layout, name in enumerate(("US", "RU")):
        if not x.XkbLockGroup(display, 0x100, layout):
            raise RuntimeError("XkbLockGroup failed")
        x.XSync(display, 0)
        # Physical V must resolve to v or Cyrillic em, respectively.
        assert group(display) == layout and x.XkbKeycodeToKeysym(display, V, layout, 0) == (0x76, 0x6cd)[layout]
        for action, mods in [("Ctrl+V", None), ("Enter", ()), ("Shift+Enter", (SHIFT,)),
                             ("Alt+Enter", (ALT,)), ("repeat", ()), ("focus", ()), ("replace", ())]:
            print(f"{name} | {action} | ", end="", flush=True)
            assert active() == target and group(display) == layout
            offset = received.stat().st_size
            if action == "repeat":
                put("text/uri-list", (file.as_uri() + "\r\n").encode())
                chord(CTRL, V)
                time.sleep(.082)
                chord(CTRL, V)
                time.sleep(.9)
                expected = ("'" + str(file) + "'").encode() * 2
                assert file.as_uri().encode() in get("text/uri-list")
            else:
                put("image/png", png)
                expected = b"\x16"
                if mods is None:
                    chord(CTRL, V)
                else:
                    history()
                    if action in ("focus", "replace"):
                        press(SUPER, True)
                        try:
                            chord(ENTER)
                            wait(lambda: active() == target, "focus did not return")
                            if action == "focus":
                                run("xdotool", "windowactivate", "--sync", other)
                            else:
                                put("UTF8_STRING", b"fresh")
                        finally:
                            press(SUPER, False)
                        time.sleep(.45)
                        assert active() == (other if action == "focus" else target)
                        if action == "focus":
                            run("xdotool", "windowactivate", "--sync", target)
                        else:
                            assert get("UTF8_STRING") == b"fresh"
                        expected = b""
                    else:
                        chord(*mods, ENTER)
                if expected:
                    wait(lambda: received.stat().st_size > offset, "no input from Ghostty")
                    if mods:
                        path, = (home / "Screenshots").glob("*.png")
                        assert path.read_bytes() == png
                        expected = (str(path) if mods == (SHIFT,) else f"[Скриншот]({path.as_uri()})").encode()
                    else:
                        assert get("image/png") == png
            time.sleep(.08)
            actual = received.read_bytes()[offset:]
            assert actual == expected, (actual, expected)
            assert guard.read_bytes() == b"" and group(display) == layout
            print("OK", flush=True)


def session(home, parent):
    # The Xephyr parent is itself inside an unmapped X window.
    window = x.XDefaultRootWindow(parent)
    for _ in range(2):
        window = x.XCreateSimpleWindow(parent, window, 0, 0, 1440, 900, 0, 0, 0)
    x.XSync(parent, 0)
    processes = []

    def launch(*args, **options):
        with (home / "session.log").open("ab") as log:
            p = sp.Popen(args, start_new_session=True, stdout=log, stderr=log, **options)
        processes.append(p)
        return p

    try:
        rd, wr = os.pipe()
        launch("Xephyr", "-displayfd", str(wr), "-noreset", "-nolisten", "tcp",
               "-parent", str(window), "-no-host-grab", pass_fds=(wr,))
        os.close(wr)
        with os.fdopen(rd) as pipe:
            if not select.select([pipe], [], [], 6)[0]:
                raise RuntimeError("Xephyr startup timeout")
            number = pipe.readline().strip()
        if not number.isdigit():
            raise RuntimeError("Xephyr failed to create display")
        os.environ.clear()
        os.environ.update(HOME=str(home), DISPLAY=":" + number, PATH="/usr/bin:/bin",
                          LANG="C.UTF-8", SHELL="/bin/sh", GDK_BACKEND="x11", GTK_A11Y="none",
                          XDG_RUNTIME_DIR=str(home), XDG_CONFIG_HOME=str(home / "config"),
                          XDG_DATA_HOME=str(home / "data"), XDG_CACHE_HOME=str(home / "cache"))
        guest = c.c_void_p(x.XOpenDisplay(None))
        if not guest:
            raise RuntimeError("Cannot connect to Xephyr")
        address = "unix:path=" + str(home / "bus")
        launch("dbus-daemon", "--session", "--nofork", "--address=" + address)
        wait(lambda: (home / "bus").exists(), "session bus missing")
        os.environ["DBUS_SESSION_BUS_ADDRESS"] = address
        exercise(home, guest, launch)
    except Exception:
        print((home / "session.log").read_text(errors="replace")[-1200:], file=sys.stderr)
        raise
    finally:
        for p in reversed(processes):
            if p.poll() is None:
                os.killpg(p.pid, signal.SIGTERM)
                try:
                    p.wait(2)
                except sp.TimeoutExpired:
                    os.killpg(p.pid, signal.SIGKILL)
                    p.wait()


if __name__ == "__main__":
    if not __debug__:
        sys.exit("Run Python without -O")
    tools = "Xephyr bspwm sxhkd ghostty setxkbmap xclip xdotool xprop dbus-daemon stty cat".split()
    missing = [cmd for cmd in tools if not shutil.which(cmd, path="/usr/bin:/bin")]
    if missing:
        skip("missing " + ", ".join(missing))
    if not os.access(EXE, os.X_OK):
        skip("build target/debug/copyboard first")
    try:
        x, xt = c.CDLL("libX11.so.6"), c.CDLL("libXtst.so.6")
    except OSError as error:
        skip(str(error))
    x.XOpenDisplay.restype = c.c_void_p
    parent = c.c_void_p(x.XOpenDisplay(None))
    if not parent:
        skip("parent X11 display unavailable")
    def terminate(*_):
        raise SystemExit(143)

    signal.signal(signal.SIGTERM, terminate)
    env = os.environ.copy()
    before = host_state(parent)
    try:
        with tempfile.TemporaryDirectory(prefix="copyboard-x11-", dir="/tmp") as tmp:
            session(Path(tmp), parent)
    finally:
        os.environ.clear()
        os.environ.update(env)
        if before != host_state(parent):
            raise RuntimeError("Parent layout, clipboard owner or profile changed during test")
