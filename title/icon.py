"""Writes the test title's icon, a white ring on blue: icon.py <out.png>"""
import struct, sys, zlib
N = 512
rows = b"".join(b"\0" + b"".join(
    b"\xff\xff\xff" if 130 < ((x - 256) ** 2 + (y - 256) ** 2) ** .5 < 180 else bytes((20, 50 + y // 6, 140 + y // 6))
    for x in range(N)) for y in range(N))
def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
open(sys.argv[1], "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 2, 0, 0, 0))
    + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))
