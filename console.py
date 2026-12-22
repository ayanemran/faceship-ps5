#!/usr/bin/env python3
"""Works with a built title on the PS5.
  console.py <PS5 address> check            : which services answer
  console.py <PS5 address> upload <folder>  : copy a built title to /data/homebrew (close it first)
  console.py <PS5 address> game <folder>    : copy the extracted game to /data/faceship/extracted
                                              (only what is not there yet, or has another size)
  console.py <PS5 address> hd <folder>      : copy a finished HD texture pack (hd/pack of a PC's
                                              FaceShip) to /data/faceship/hd/pack
  console.py <PS5 address> watch [seconds]  : show and save what a test title says
"""
import importlib.util, re, socket, sys, time
from concurrent.futures import ThreadPoolExecutor
from ftplib import FTP
from pathlib import Path

HERE = Path(__file__).resolve().parent
SERVICES = {"program loader": 9021, "system log": 3232, "file transfer": 2121}
OURS = re.compile(r"\[(radv-smoke|faceship)[]:]")
STARTS = re.compile(r"\] ((RADV smoke|FaceShip title) test|FaceShip) starts")
ENDS = re.compile(r"\] ((RADV smoke|FaceShip title) test|FaceShip) ends")
DEATH = re.compile(r"fatal signal|GPU_FAULT|gpu fault|App Crash|eboot\.bin\).*exited on signal", re.I)


def check(host):
    for name, port in SERVICES.items():
        try:
            socket.create_connection((host, port), timeout=3).close()
            print(f"{name} (port {port}): running")
        except OSError:
            print(f"{name} (port {port}): NOT running")


def upload(host, folder):
    # The author's own upload steps: each file goes under a temporary name, then replaces the old one.
    path = HERE / "work/PS5_Vulkan/tools/deploy-title-folder.py"
    spec = importlib.util.spec_from_file_location("deploy_title", path)
    deploy = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(deploy)
    folder = Path(folder).resolve()
    if not (folder / "eboot.bin").is_file() or not re.fullmatch(r"PPSA\d{5}", folder.name):
        sys.exit(f"{folder} is not a built title")
    files = sorted(p.relative_to(folder).as_posix() for p in folder.rglob("*") if p.is_file())
    files = [f for f in files if f not in deploy.LAST] + list(deploy.LAST)
    made = set()
    with FTP() as ftp:
        ftp.connect(host, SERVICES["file transfer"], timeout=30)
        ftp.login()
        ftp.voidcmd("TYPE I")
        for name in files:
            size = (folder / name).stat().st_size
            remote = f"/data/homebrew/{folder.name}/{name}"
            print(f"  {name} ({size:,} bytes)", flush=True)
            deploy.upload(ftp, folder / name, remote, made)
            stored = deploy.remote_size(ftp, remote)
            # The console may store a program file a little larger than it was sent.
            if stored is None or stored < size:
                sys.exit(f"{name} did not arrive whole ({stored} bytes)")
    print(f"{folder.name} is on the console.")


def game(host, folder):
    # The player's own files, from their own disc: only ever to their own console.
    folder = Path(folder).resolve()
    if not (folder / "sys/main.dol").is_file():
        sys.exit(f"{folder} is not an extracted game")
    top = "/data/faceship/extracted"
    files = sorted(p for p in folder.rglob("*") if p.is_file())
    by_folder, sent, began = {}, 0, time.time()
    for f in files:
        by_folder.setdefault(f.parent.relative_to(folder).as_posix(), []).append(f)

    def listing(ftp, at):
        lines, sizes = [], {}
        try:
            ftp.retrlines("LIST " + at, lines.append)
        except Exception:
            return None
        for line in lines:
            part = line.split(None, 8)
            if len(part) == 9 and line[0] == "-":
                sizes[part[8]] = int(part[4])
        return sizes

    with FTP() as ftp:
        ftp.connect(host, SERVICES["file transfer"], timeout=60)
        ftp.login()
        ftp.voidcmd("TYPE I")
        made = set()
        for name, inside in sorted(by_folder.items()):
            at = top if name == "." else f"{top}/{name}"
            path = ""
            for part in at.strip("/").split("/"):
                path += "/" + part
                if path not in made and path.startswith("/data/faceship"):
                    made.add(path)
                    try:
                        ftp.mkd(path)
                    except Exception:
                        pass  # there already
            there = listing(ftp, at) or {}
            for f in inside:
                if there.get(f.name) != f.stat().st_size:
                    with f.open("rb") as data:
                        ftp.storbinary(f"STOR {at}/{f.name}", data, 1 << 20)
                    sent += f.stat().st_size
            there = listing(ftp, at) or {}
            wrong = [f.name for f in inside if there.get(f.name) != f.stat().st_size]
            if wrong:
                sys.exit(f"{at}: did not arrive whole: {wrong[:5]}")
            print(f"  {name}: {len(inside)} files ({sent >> 20} MB sent, {time.time() - began:.0f} s)", flush=True)
    print(f"The game's {len(files)} files are on the console.")


def hd(host, folder):
    # Made from the player's own game: only ever to their own console.
    folder = Path(folder).resolve()
    if not (folder / "pack.toml").is_file():
        sys.exit(f"{folder} is not a finished HD texture pack")
    top, began = "/data/faceship/hd/pack", time.time()
    want = {p.name: p.stat().st_size for p in folder.iterdir() if p.is_file()}

    def connect():
        ftp = FTP()
        ftp.connect(host, SERVICES["file transfer"], timeout=60)
        ftp.login()
        ftp.voidcmd("TYPE I")
        return ftp

    def listing(ftp):
        lines = []
        ftp.retrlines("LIST " + top, lines.append)
        return {part[8]: int(part[4]) for part in (line.split(None, 8) for line in lines) if part[0][0] == "-"}

    first = connect()
    for path in ("/data/faceship/hd", top):
        try:
            first.mkd(path)
        except Exception:
            pass  # there already
    there = listing(first)
    todo = [n for n in want if n != "pack.toml" and there.get(n) != want[n]]
    print(f"{len(todo)} of {len(want)} files to send", flush=True)

    def send(names):
        with connect() as ftp:
            for name in names:
                with (folder / name).open("rb") as data:
                    ftp.storbinary(f"STOR {top}/{name}", data, 1 << 20)

    with ThreadPoolExecutor(6) as pool:
        parts = [pool.submit(send, todo[i:i + 100]) for i in range(0, len(todo), 100)]
        for i, part in enumerate(parts, 1):
            part.result()
            print(f"  {min(i * 100, len(todo))} sent, {time.time() - began:.0f} s", flush=True)
    first = connect()
    there = listing(first)
    wrong = [n for n in want if n != "pack.toml" and there.get(n) != want[n]]
    if wrong:
        sys.exit(f"{len(wrong)} files did not arrive whole, such as {wrong[:3]}: run this again")
    # Last, as the pack's builder does: FaceShip takes a pack with this file for a finished one.
    with (folder / "pack.toml").open("rb") as data:
        first.storbinary(f"STOR {top}/pack.toml", data)
    print(f"The HD texture pack's {len(want)} files are on the console.")


def watch(host, seconds):
    log = HERE / "work/logs" / time.strftime("title-%Y%m%d-%H%M%S.log")
    log.parent.mkdir(parents=True, exist_ok=True)
    s = socket.create_connection((host, SERVICES["system log"]), timeout=10)
    opened, pending, started, dying, ended = time.time(), b"", False, None, None
    s.settimeout(1)
    with log.open("w") as out:
        print("Listening. Wait for 'Start the title now'.", flush=True)
        told = False
        while time.time() - opened < seconds and not (dying and time.time() - dying > 5):
            # A few seconds more after the end, to see whether the title closes without a crash.
            if ended and time.time() - ended > 10:
                break
            # The console first repeats old lines; they are saved but not taken for this run.
            if not told and time.time() - opened > 4:
                told = True
                print("Start the title now.", flush=True)
            try:
                data = s.recv(65536)
            except socket.timeout:
                continue
            if not data:
                break
            *lines, pending = (pending + data).split(b"\n")
            for line in (l.decode("utf-8", "replace").rstrip("\r") for l in lines):
                out.write(line + "\n"); out.flush()
                if not told:
                    continue
                if OURS.search(line) or DEATH.search(line):
                    print(line, flush=True)
                started |= bool(STARTS.search(line))
                if started and ENDS.search(line):
                    ended = ended or time.time()
                if DEATH.search(line) and not dying:
                    dying = time.time()
    if ended:
        print(f"\nThe test finished, {'then the title crashed while closing' if dying else 'with no crash after it'}. Full log: {log}")
        return
    print(f"\nThe test did not finish ({'it crashed' if dying else 'started' if started else 'it never started'}). Full log: {log}")
    sys.exit(3)


args = sys.argv[1:]
if len(args) == 2 and args[1] == "check":
    check(args[0])
elif len(args) == 3 and args[1] == "upload":
    upload(args[0], args[2])
elif len(args) == 3 and args[1] == "game":
    game(args[0], args[2])
elif len(args) == 3 and args[1] == "hd":
    hd(args[0], args[2])
elif len(args) in (2, 3) and args[1] == "watch":
    watch(args[0], float(args[2]) if len(args) == 3 else 300)
else:
    sys.exit(__doc__)
