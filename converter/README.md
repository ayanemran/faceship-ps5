# The converter

Turns the game's PowerPC code straight into x86-64 code, with no compiler, so that a PS5 can do it itself from the
player's own `main.dol`. FaceShip's `sb4_recomp` finds the functions; `src/translate.rs` writes each instruction's code;
`src/load.rs` puts it in memory that runs. What is rare, and every access to hardware registers, goes to FaceShip's
interpreter, one instruction at a time.

- `code/` takes the place of the generated code (`game/code/table`); `folder.sh` makes a game folder that uses it.
- `cargo test --release --test agree`: every instruction, alone and in sequences, does what the recompiled code and the
  interpreter do.
- `cargo run --release --example measure -- <main.dol> <sb4.cfg>`: a whole game's conversion, timed.
- `./title.sh converted`: the PS5 title, PPSA96405, with a folder of its own, `/data/faceship-test`. With no game there, its first
  start looks for the player's disc image in that folder and on USB drives, unpacks it (`first_start.rs` of FaceShip's `crates/disc`,
  `first_start` in `game/app/src/ps5.rs`), and opens the title again. An encrypted image (`.iso`, `.wbfs`) is refused: it would need the Wii's key.

On a PC (i7-14700F), 2026-12-22: 50,014 functions in 0.4 s, 53 MB of code. On the title screen the game's thread takes about
11% longer a frame than with compiled code (3.73 ms against 3.17 to 3.50), and draws the same. On the console: 0.49 s, and it plays well (CONSOLE-RESULTS.md).

Unpacking, on a PC: from a plain disc image made of the unpacked files, every file came back the same. On the
console, from a real `.rvz`: 286 s, and the game starts (CONSOLE-RESULTS.md).

`./title.sh share`, then `./share.sh`: the same fit to be given to others, `work/share/FaceShip-PS5-<version>.zip`, as PPSA96402 with
`/data/faceship`. Its icon is drawn by `title/icon-share.py`, its licences go with it, and `title/share-check.rs` looks through it for
anything of the game's files. It publishes nothing.

Still to do: the European and Japanese versions (`FACESHIP_REGION` as it is built, not tried).
