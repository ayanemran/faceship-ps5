# Results on the console (PS5, firmware 13.20, Y2JB, elfldr on port 9021)

## Probe 1, 2026-12-22
- Rust's std starts, prints and writes through the loader's socket: the link, emulated TLS at start
  and stdout work. The panic message was printed.
- `clock` failed: `clock_nanosleep` gives 78 (ENOSYS). std's `thread::sleep` uses it.
  Mended in `shim.c` (`__wrap_clock_nanosleep`, over the console's `nanosleep`) and `ps5-link.sh`.
- Nothing after `clock` ran.

## Probe 2, 2026-12-22: 0 of 8 failed (run as a payload, not yet as an installed title)
- Panics are caught, so unwinding works. Sleep is right (100.1 ms for 100) with the mended call.
- HashMap seeds, files (stat and dirent layouts match), 8 threads with thread locals and a condvar.
- 16 cores reported; AVX2, FMA and MOVBE present, as the recompiled code wants (x86-64-v3).
- Guest memory: 4 GB reserved, 88 MB made usable and written. `crates/runtime/src/mem.rs` can stay.
- Heap: 2048 MB allocated and written (the test stops there).
- `std::env::current_exe()` fails (os error 2). FaceShip finds files beside its program with it, so
  the port must give it a fixed folder (the title's, or one under `/data`). Places that call it:

  - `crates/hd/src/manage.rs:845`
  - `crates/hw/src/crash.rs:493`
  - `crates/hw/src/crash.rs:608`
  - `crates/hw/src/crash.rs:1426`
  - `crates/hw/src/crash.rs:1497`
  - `crates/hw/src/crash.rs:1601`
  - `crates/sdl/src/lib.rs:59`
  - `crates/render/src/gpu.rs:803`
  - `crates/render/src/gpu.rs:827`
  - `crates/render/src/gpu.rs:842`
  - `crates/render/src/window/sdl.rs:418`
  - `crates/input/src/sdl.rs:287`
  - `game/app/src/main.rs:631`
  - `game/app/src/main.rs:698`
  - `game/app/src/main.rs:708`
  - `game/app/src/main.rs:719`
  - `game/app/src/main.rs:725`
  - `game/app/src/main.rs:1223`

Next: steps 2 and 3 of `CLAUDE.md` (graphics driver, packaging as a title), then this probe again
as a title, since a title has other memory limits and another sandbox.

## Graphics driver test, 2026-12-22: 153 passed, 1 failed (as an installed title, PPSA99014)
- PS5_Vulkan `7f492b4`, PS5_Mesa `1ba9874`, debug build, with kstuff and ShadowMountPlus running.
- RADV starts on firmware 13.20 and reports "PlayStation 5 GPU (RADV NAVI21), Vulkan 1.4.354".
  No crash and no GPU fault.
- Presenting works through `VK_KHR_display`: one 3840x2160 display, 60 frames, paced at 59.94 Hz.
- The one FAIL is "display: its modes". The test has room for fewer modes than the display's two, and
  counts the shortened list as an error. The author's run fails the same check. Not a driver fault.
- Only the debug build has run; the release build (for the game) has not.
