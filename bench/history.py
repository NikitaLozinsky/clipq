"""Run only in a disposable X11 display with its own D-Bus session."""

import socket, os, pathlib, sqlite3, subprocess as sp, sys, tempfile, time, zlib, struct

if not __debug__ or os.environ.get("COPYBOARD_TEST_DISPLAY") != os.environ["DISPLAY"]:
    sys.exit("Use bench/run.py")
exe = pathlib.Path(sys.argv[1]).resolve()


def chunk(name, data):
    return (
        struct.pack(">I", len(data))
        + name
        + data
        + struct.pack(">I", zlib.crc32(name + data))
    )


def png(i):
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", 160, 100, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress((b"\0" + i.to_bytes(3, "little") * 160) * 100))
        + chunk(b"IEND", b"")
    )


def seed(i):
    k = i % 5
    text = f"row-{i} " + ("пример " * 40)
    uri = f"file:///tmp/sample-{i}.txt" if k == 3 else ""
    pic = png(i) if k == 4 else None
    return (
        i,
        2 if uri else 1 if pic else 0,
        "" if pic else uri[7:] if uri else text,
        "<p>" + text + "</p>" if k == 2 else None,
        uri,
        pic,
        pic,
        160,
        100,
        i,
        1000000 + i,
    )


def run(n, home):
    os.environ.update(
        HOME=str(home),
        XDG_DATA_HOME=str(home / "data"),
        XDG_CONFIG_HOME=str(home / "config"),
        XDG_RUNTIME_DIR=str(home),
    )
    cfg = home / "config/copyboard"
    cfg.mkdir(parents=True)
    (cfg / "config.json").write_text('{"max_items":10000,"animations":false}')
    sp.check_output([exe, "list"])
    path = home / "data/copyboard/history.db"
    db = sqlite3.connect(path)
    db.executemany(
        "insert into items(id,kind,text,html,uris,image,thumb,width,height,hash,created) values(?,?,?,?,?,?,?,?,?,?,?)",
        (seed(i) for i in range(1, n + 1)),
    )
    db.commit()
    db.close()
    print("size", n, path.stat().st_size, flush=True)
    log = home / "log"
    with log.open("w") as out:
        daemon = sp.Popen([exe, "daemon"], stderr=out)

    def memory():
        return [
            int(l.split()[1])
            for l in pathlib.Path(f"/proc/{daemon.pid}/smaps_rollup")
            .read_text()
            .splitlines()
            if l.startswith(("Rss:", "Pss:"))
        ]

    def wait(mark):
        start = time.monotonic()
        while time.monotonic() - start < 40:
            line = f.readline()
            if not line:
                if daemon.poll() != None:
                    break
                time.sleep(0.001)
            elif line.startswith(mark):
                return line.strip()
            elif line.startswith(("db ", "texture ", "refresh ")):
                print(line.strip())
        raise RuntimeError(log.read_text()[-500:])

    try:
        time.sleep(0.7)
        print("before", memory())
        with log.open() as f:
            for i in range(31):
                start = time.monotonic()
                sp.check_call([exe, "show"], timeout=8)
                wait("paint")
                print("frame", round((time.monotonic() - start) * 1000, 2), flush=True)
                if i in range(1, 21):
                    for key in ["x", "BackSpace"]:
                        sp.check_call(["xdotool", "key", key])
                        print(wait("search "))
                    sp.run(
                        ["xclip", "-sel", "c"],
                        input=f"new {n} {i}".encode(),
                        stdout=sp.DEVNULL,
                        stderr=sp.DEVNULL,
                        check=True,
                    )
                    print(wait("refresh "))
                with socket.socket(socket.AF_UNIX) as client:
                    client.settimeout(35)
                    client.connect(str(home / "copyboard.sock"))
                    client.sendall(b"result hide\n")
                    assert client.recv(100).strip() == b"done"
                time.sleep(0.12)
        print("after", memory(), flush=True)
    finally:
        daemon.terminate()
        daemon.wait()


wm = sp.Popen(["bspwm", "-c", "/dev/null"])
try:
    for n in [50, 500, 5000]:
        with tempfile.TemporaryDirectory() as tmp:
            run(n, pathlib.Path(tmp))
finally:
    wm.terminate()
    wm.wait()
