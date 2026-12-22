#!/usr/bin/env python3
"""FaceShip's installer for the PS5: a page in the browser that builds the game from the player's own
disc image and copies it to their console. Start it with install.sh (or "Install FaceShip.bat").

It only runs this kit's own scripts, in order. What is done already is not done again, so pressing
Build a second time carries on where it stopped. Only this PC can open the page.
"""
import hashlib, json, os, re, secrets, shutil, signal, socket, subprocess, sys, threading, time, webbrowser
from ftplib import FTP
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
WORK = HERE / "work"
SHIP = WORK / "Faceship"
TITLE = WORK / "dist/PPSA96402"
MADE = WORK / "installer.json"  # what was built, and from what
LOG = WORK / "logs/installer.log"
KEY = secrets.token_urlsafe(16)
WSL = "microsoft" in os.uname().release.lower()
STEPS = {
    "tools": "Get the build tools",
    "driver": "Build the graphics driver",
    "disc": "Read your disc image",
    "build": "Build the game",
    "hd": "Make the HD textures",
    "send": "Copy everything to your PS5",
}


class Stop(Exception):
    """Something the player should read."""


def saved():
    try:
        return json.loads(MADE.read_text())
    except (OSError, ValueError):
        return {}


def save(**what):
    WORK.mkdir(exist_ok=True)
    new = MADE.with_suffix(".new")
    new.write_text(json.dumps({**saved(), **what}, indent=1))
    new.replace(MADE)


def linux_path(text):
    """A path as the player gave it; Windows' own (E:\\Games) become the ones Ubuntu has for them."""
    text = text.strip().strip('"')
    if m := re.match(r"^([A-Za-z]):[\\/]*(.*)$", text):
        text = f"/mnt/{m[1].lower()}/" + m[2].replace("\\", "/")
    return Path(text).expanduser()


def patches(folder):
    files = sorted(HERE.glob(f"patches/{folder}*.patch"))
    return hashlib.sha256(b"".join(f.read_bytes() for f in files)).hexdigest()


def jobs():
    memory = os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") >> 30
    return max(1, min(os.cpu_count() or 1, 12, memory))


def graphics_card():
    """Whether HD textures can be made here: that needs a graphics card, which WSL's Vulkan has not."""
    return not WSL and any(Path("/dev/dri").glob("renderD*"))


class Build:
    def __init__(self):
        self.lock = threading.Lock()
        self.process, self.stopping, self.running = None, False, False
        self.steps, self.lines, self.error, self.done = [], [], "", ""

    def state(self):
        return {"running": self.running, "steps": self.steps, "log": self.lines[-300:], "error": self.error, "done": self.done}

    def say(self, line):
        self.lines.append(line)
        del self.lines[:-2000]
        with LOG.open("a") as f:
            f.write(line + "\n")

    def run(self, *command, cwd=HERE, env=None):
        if self.stopping:
            raise Stop("Stopped.")
        self.say("$ " + " ".join(map(str, command)))
        env = {**os.environ, "PATH": f"{Path.home()}/.cargo/bin:{os.environ['PATH']}", "CARGO_BUILD_JOBS": str(jobs()),
               "CARGO_TERM_COLOR": "never", "RUSTUP_TOOLCHAIN": "1.97.0", "PYTHONUNBUFFERED": "1", **(env or {})}
        p = subprocess.Popen([str(c) for c in command], cwd=cwd, env=env, text=True, errors="replace", stdin=subprocess.DEVNULL,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True)
        self.process = p
        if self.stopping:
            self.stop()
        for line in p.stdout:
            self.say(line.rstrip())
        code = p.wait()
        self.process = None
        if self.stopping:
            raise Stop("Stopped. Press Build to carry on from here.")
        if code:
            last = next((x for x in reversed(self.lines) if x.strip()), "")
            raise Stop(f"This step did not finish: {last}")

    def stop(self):
        self.stopping = True
        if p := self.process:
            try:
                os.killpg(p.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass

    def start(self, image, hd, pack, console):
        with self.lock:
            if self.running:
                raise Stop("It is building already.")
            plan = self.check(image, hd, pack, console)
            self.running, self.stopping, self.error, self.done, self.lines = True, False, "", "", []
            self.steps = [{"id": s, "name": STEPS[s], "state": "waiting"} for s in plan]
        save(image=str(plan["disc"]), hd=hd, pack=pack, console=console)
        threading.Thread(target=self.all, args=(plan,), daemon=True).start()

    def check(self, image, hd, pack, console):
        """What to do, with what each step needs; says at once what would only fail later."""
        if not image.strip():
            raise Stop("Choose your disc image first.")
        image = linux_path(image)
        if not image.is_file():
            raise Stop(f"There is no file at {image}.")
        if image.suffix.lower() not in (".rvz", ".wia"):
            raise Stop("The disc image must be an RVZ file. Dolphin makes one from other kinds: right-click the game, Convert File, RVZ.")
        plan = {"tools": None, "driver": None, "disc": image, "build": None}
        folder = None
        if hd == "have":
            folder = linux_path(pack) if pack.strip() else None
            folder = folder and next((f for f in (folder, folder / "pack", folder / "hd/pack") if (f / "pack.toml").is_file()), None)
            if not folder:
                raise Stop("That is not a finished HD texture pack: it should be the folder hd/pack of FaceShip on your PC, with pack.toml in it.")
        elif hd == "make":
            if not graphics_card():
                raise Stop("HD textures cannot be made here: Ubuntu inside Windows cannot use the graphics card for it.")
            plan["hd"], folder = None, SHIP / "hd/pack"
        elif hd != "no":
            raise Stop("Choose whether you want HD textures.")
        if console.strip():
            console = console.strip()
            if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]*", console):
                raise Stop("The PS5's address looks like 192.168.1.20.")
            self.reach(console)
            plan["send"] = (console, folder)
        if not (WORK / "PS5_Mesa").is_dir() and shutil.disk_usage(HERE).free < 25 << 30:
            raise Stop("The build needs about 25 GB of free space.")
        return plan

    @staticmethod
    def reach(console):
        try:
            socket.create_connection((console, 2121), timeout=4).close()
        except OSError:
            raise Stop(f"No PS5 with ftpsrv running answers at {console}. Start ftpsrv on it, or leave the address empty to build only.") from None

    def all(self, plan):
        try:
            LOG.parent.mkdir(parents=True, exist_ok=True)
            LOG.write_text("")
            for step in self.steps:
                step["state"], began = "running", time.time()
                try:
                    getattr(self, "do_" + step["id"])(plan[step["id"]])
                except BaseException:
                    step["state"] = "failed"
                    raise
                step["state"], step["seconds"] = "done", round(time.time() - began)
            self.done = "FaceShip is on your PS5. Start it from the home screen." if "send" in plan else f"Built, and kept in {TITLE}. Fill in your PS5's address and press Build to send it."
        except Stop as e:
            self.error = str(e)
        except Exception as e:
            self.error = f"{type(e).__name__}: {e}"
        finally:
            self.running = False

    def do_tools(self, _):
        self.run("bash", "setup.sh")
        if not (WORK / ".driver-setup").is_file():
            self.run("bash", "driver.sh", "setup")
            (WORK / ".driver-setup").touch()

    def do_driver(self, _):
        archive = WORK / "PS5_Vulkan/.deps/native/radv-release/lib/libvulkan_radeon.ps5.a"
        source = patches("ps5-mesa/")
        if not archive.is_file() or saved().get("driver") != source:
            self.run("bash", "driver.sh", "release")
            save(driver=source)
        self.run("bash", "driver.sh", "runtime")

    def do_disc(self, image):
        about = image.stat()
        source = [str(image), about.st_size, int(about.st_mtime), patches("")]
        out = SHIP / "extracted"
        if saved().get("disc") == source and (out / "sys/main.dol").is_file() and (SHIP / "game/code/table").is_dir():
            return self.say("This disc image was read before.")
        save(disc=None)
        self.run("cargo", "build", "--release", "--ignore-rust-version", "-p", SB4, "--bin", "sb4", cwd=SHIP)
        sb4, new = SHIP / "target/release/sb4", SHIP / "extracted.new"
        # Read whole into a new folder, so files of another version of the game never mix with it.
        shutil.rmtree(new, ignore_errors=True)
        self.run(sb4, "extract", image, "--out", new, cwd=SHIP)
        if not (new / "sys/main.dol").is_file():
            raise Stop("The game was not found in that disc image.")
        name = (new / "sys/boot.bin").read_bytes()[:6].decode("ascii", "replace") if (new / "sys/boot.bin").is_file() else "SB4"
        if not name.startswith("SB4"):
            shutil.rmtree(new)
            raise Stop(f"That is another game ({name}), not Super Mario Galaxy 2.")
        shutil.rmtree(out, ignore_errors=True)
        new.rename(out)
        self.run(sb4, "recompile", "extracted", cwd=SHIP)
        save(disc=source)

    def do_build(self, _):
        self.run("bash", "title.sh", "game")

    def do_hd(self, _):
        self.run(SHIP / "target/release/sb4", "hd-pack", cwd=SHIP)

    def do_send(self, where):
        console, pack = where
        self.reach(console)
        if playing(console):
            raise Stop("FaceShip is open on your PS5. Close it there, then press Build again.")
        self.run(sys.executable, "console.py", console, "game", SHIP / "extracted")
        if pack:
            self.run(sys.executable, "console.py", console, "hd", pack)
        self.run(sys.executable, "console.py", console, "upload", TITLE)


SB4 = "sb4"  # the package that has FaceShip's own tool


def playing(console):
    """Whether ShadowMountPlus last saw FaceShip start. Its files must not change while it runs."""
    parts = []
    try:
        with FTP() as ftp:
            ftp.connect(console, 2121, timeout=15)
            ftp.login()
            ftp.retrbinary("RETR /data/shadowmount/debug.log", parts.append)
    except Exception:
        return False
    lines = [x for x in b"".join(parts).decode("utf-8", "replace").splitlines() if "[GAME]" in x and TITLE.name in x]
    return bool(lines) and "started" in lines[-1]


def browse(at, folders_only):
    if not at:
        at = str(next((p for p in (Path("/mnt/c/Users"), Path.home()) if p.is_dir()), Path("/")))
    folder = linux_path(at)
    if folder.is_file():
        folder = folder.parent
    entries = []
    try:
        for e in os.scandir(folder):
            try:
                is_folder = e.is_dir()
            except OSError:
                continue
            if e.name[0] in ".$" or not is_folder and (folders_only or not e.name.lower().endswith((".rvz", ".wia"))):
                continue
            entries.append({"name": e.name, "path": e.path, "folder": is_folder})
    except OSError as e:
        raise Stop(f"{folder} cannot be opened: {e.strerror}") from None
    entries.sort(key=lambda e: (not e["folder"], e["name"].lower()))
    drives = [str(p) for p in sorted(Path("/mnt").glob("?")) if os.path.ismount(p)] if WSL else ["/"]
    return {"at": str(folder), "up": str(folder.parent), "drives": [str(Path.home()), *drives], "entries": entries}


BUILD = Build()


class Page(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def answer(self, body, kind="application/json", code=200):
        body = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", kind + "; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Referrer-Policy", "no-referrer")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path == f"/?key={KEY}":
            return self.answer((HERE / "installer.html").read_bytes(), "text/html")
        self.answer(b"Open the installer with the address it printed.", "text/plain", 403)

    def do_POST(self):
        # The key is known only to the page this program opened: no other site can start anything.
        if not secrets.compare_digest(self.headers.get("X-Key", ""), KEY):
            return self.answer({"error": "This page is from an earlier start. Open the installer again."}, code=403)
        try:
            size = min(int(self.headers.get("Content-Length") or 0), 1 << 16)
            ask = json.loads(self.rfile.read(size) or b"{}")
            text = lambda name: str(ask.get(name) or "")
            if self.path == "/state":
                return self.answer(BUILD.state())
            if self.path == "/begin":
                old = saved()
                return self.answer({k: old.get(k) or "" for k in ("image", "hd", "pack", "console")} | {"can_make": graphics_card()})
            if self.path == "/browse":
                return self.answer(browse(text("at"), bool(ask.get("folders"))))
            if self.path == "/build":
                BUILD.start(text("image"), text("hd") or "no", text("pack"), text("console"))
                return self.answer(BUILD.state())
            if self.path == "/stop":
                BUILD.stop()
                return self.answer(BUILD.state())
            self.answer({"error": "Unknown."}, code=404)
        except Stop as e:
            self.answer({"error": str(e)}, code=400)
        except (ValueError, OSError) as e:
            self.answer({"error": str(e)}, code=400)


def main():
    server = ThreadingHTTPServer(("127.0.0.1", int(os.environ.get("INSTALLER_PORT", 0))), Page)
    url = f"http://localhost:{server.server_port}/?key={KEY}"
    print(f"The installer is open in your browser. If it is not, go to:\n  {url}\nKeep this window open while it builds. Ctrl+C closes it.", flush=True)
    if "--no-browser" not in sys.argv:
        if WSL and Path("/mnt/c/Windows/explorer.exe").exists():
            subprocess.Popen(["/mnt/c/Windows/explorer.exe", url], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        else:
            webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        BUILD.stop()


if __name__ == "__main__":
    main()
