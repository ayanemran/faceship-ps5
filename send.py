#!/usr/bin/env python3
"""Sends a program to the PS5's ELF loader and prints what it says: send.py <PS5 address> <file.elf>"""
import socket, sys
if len(sys.argv) != 3:
    sys.exit(__doc__)
with open(sys.argv[2], "rb") as f:
    elf = f.read()
s = socket.create_connection((sys.argv[1], 9021), timeout=10)
s.sendall(elf)
s.shutdown(socket.SHUT_WR)
s.settimeout(30)
try:
    while data := s.recv(4096):
        sys.stdout.write(data.decode("utf-8", "replace")); sys.stdout.flush()
except socket.timeout:
    print("[no more output for 30 seconds]")
