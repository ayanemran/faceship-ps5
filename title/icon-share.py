"""The shared title's icon, drawn here and of nobody's game: a ringed planet among stars. icon-share.py <out.png>"""
import math, random, struct, sys, zlib
N = 512
random.seed(96402)
stars = [(random.random() * N, random.random() * N, random.choice((.8, 1.2, 2.2)), .4 + .6 * random.random()) for _ in range(90)]
CX, CY, R, TILT = 256, 246, 118, math.radians(-20)

def mix(a, b, t):
    t = min(1, max(0, t))
    return tuple(x + (y - x) * t for x, y in zip(a, b))

def ring(x, y):
    """How much of the ring is here, and whether before the planet."""
    u = (x - CX) * math.cos(TILT) + (y - CY) * math.sin(TILT)
    v = -(x - CX) * math.sin(TILT) + (y - CY) * math.cos(TILT)
    d = math.hypot(u, v / .27)
    edge = lambda e: min(1, max(0, (d - e) / 3))
    return (edge(152) - edge(178)) + (edge(185) - edge(212)) * .8, v > 0

glow = {}
for sx, sy, size, light in stars:
    for y in range(int(sy) - 6, int(sy) + 7):
        for x in range(int(sx) - 6, int(sx) + 7):
            glow[x, y] = glow.get((x, y), 0) + light * math.exp(-((x - sx) ** 2 + (y - sy) ** 2) / size ** 2)

def colour(x, y):
    c = mix((16, 14, 58), (74, 34, 120), y / N)
    c = mix(c, (255, 250, 235), glow.get((x, y), 0))
    at, before = ring(x, y)
    if not before:
        c = mix(c, (255, 214, 110), at)
    d = math.hypot(x - CX, y - CY)
    light = 1 - math.hypot(x - CX + 45, y - CY + 50) / 210
    c = mix(c, mix((28, 40, 120), (120, 214, 255), light), R - d)
    if before:
        c = mix(c, (255, 226, 130), at)
    return bytes(int(v) for v in c)

rows = b"".join(b"\0" + b"".join(colour(x, y) for x in range(N)) for y in range(N))
def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
open(sys.argv[1], "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 2, 0, 0, 0))
    + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))
