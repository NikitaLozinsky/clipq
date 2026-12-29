import math, statistics, sys


def stats(a):
    return f"{statistics.median(a):.2f}/{sorted(a)[math.ceil(.95*len(a))-1]:.2f}"


for file in sys.argv[1:]:
    for block in open(file).read().split("size ")[1:]:
        lines = block.splitlines()

        def values(k):
            return [
                float(l.split()[1]) / (1 if k == "frame" else 1000)
                for l in lines
                if l.startswith(k + " ")
            ]

        db, tex, refresh, frames, search = map(
            values, ["db", "texture", "refresh", "frame", "search"]
        )
        assert len(frames) == 31 and len(refresh) == 21 and len(search) == 40
        print(
            lines[0],
            *(round(x, 2) for x in [db[0], sum(tex), refresh[0], frames[0]]),
            len(tex),
            *(
                stats(a)
                for a in (frames[1:], search[::2], search[1::2], refresh[1:], db[1:])
            ),
            *[l for l in lines if l.startswith(("before", "after"))],
        )
