"""The licence texts of the Rust crates in the `cargo metadata` documents on stdin, each text once."""
import json, pathlib, sys

texts, left, rest = {}, sys.stdin.read().strip(), {}
while left:
    found, end = json.JSONDecoder().raw_decode(left)
    left = left[end:].strip()
    for p in found["packages"]:
        if not p["source"]:
            continue
        name, folder = f"{p['name']} {p['version']}", pathlib.Path(p["manifest_path"]).parent
        files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(("licen", "copying", "notice", "unlicense"))]
        for f in files:
            texts.setdefault(f.read_text(errors="replace").strip(), set()).add(name)
        if not files:
            rest[name] = (p["license"], ", ".join(p["authors"]))
print("Rust crates in FaceShip's tools and the installer, and the licences they come with.\n")
for name, (kind, by) in sorted(rest.items()):
    print(f"{name}: {kind}" + (f" ({by})" if by else ""))
for text, names in sorted(texts.items(), key=lambda t: sorted(t[1])):
    print("\n" + "=" * 90 + "\n" + ", ".join(sorted(names)) + "\n\n" + text)
