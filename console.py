#!/usr/bin/env python3
"""Works with a built title on the PS5.
  console.py <PS5 address> check            : which services answer
  console.py <PS5 address> upload <folder>  : copy a built title to /data/homebrew (close it first)
  console.py <PS5 address> watch [seconds]  : show and save what a test title says
"""
import importlib.util, re, socket, sys, time
from ftplib import FTP
from pathlib import Path

HERE = Path(__file__).resolve().parent
SERVICES = {"program loader": 9021, "system log": 3232, "file transfer": 2121}
OURS = re.compile(r"\[(radv-smoke|faceship)[]:]")
STARTS = re.compile(r"\] (RADV smoke|FaceShip title) test starts")
ENDS = re.compile(r"\] (RADV smoke|FaceShip title) test ends")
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
elif len(args) in (2, 3) and args[1] == "watch":
    watch(args[0], float(args[2]) if len(args) == 3 else 300)
else:
    sys.exit(__doc__)
