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

Next: the next steps (graphics driver, packaging as a title), then this probe again
as a title, since a title has other memory limits and another sandbox.

## Graphics driver test, 2026-12-22: 153 passed, 1 failed (as an installed title, PPSA99014)
- PS5_Vulkan `7f492b4`, PS5_Mesa `1ba9874`, debug build, with kstuff and ShadowMountPlus running.
- RADV starts on firmware 13.20 and reports "PlayStation 5 GPU (RADV NAVI21), Vulkan 1.4.354".
  No crash and no GPU fault while the tests ran.
- Presenting works through `VK_KHR_display`: one 3840x2160 display, 60 frames, paced at 59.94 Hz.
- The one FAIL is "display: its modes". The driver offers three sizes (4K, 1440p, 1080p) and the test
  has room for two, so it takes the shortened list for an error. The author's run fails the same
  check. Not a driver fault.
- No 120 Hz mode was offered in this run (the first mode was 59.94 Hz).
- After "smoke test ends", the title's exit was reported as a crash: signal 12 (SIGSYS), and the PS5
  showed "Something went wrong with this game or app". All tests had finished by then. The author
  records the same signal inside libkernel during `exit()` (PS5_Vulkan docs/HARDWARE_FINDINGS.md).
  Our title must close another way, or it will show this screen each time.
- Only the debug build has run; the release build (for the game) has not.

## Rust title, run 1, 2026-12-22: 1 of 9 failed (installed title, PPSA96401)
- Rust drew through ash and the release RADV: 3840x2160, 510 frames in 8.47 s at 59.94 Hz. The owner
  saw red, green, blue and the fade.
- It closed with no error screen, by `sceSystemServiceLoadExec("exit")`. The log then shows
  SceSysCore.elf ending on signal 12: that is the system's helper, not the title.
- Panics, clock, hashing, files, threads and a 2048 MB heap pass as in the payload.
- FAIL guest memory: `mmap` of 4 GB with PROT_NONE gives ENOMEM. A title's mmaps come out of its
  flexible budget (448 MB by the SDK fork's docs). FaceShip's mem.rs reserves 1 GB, not the 4 GB
  tested so far; that would be refused too. The SDK's `ps5_vrange_reserve` is the way (run 2).
- A title can write in /data, /app0 and /download0 here. /temp0 and /savedata0 do not exist.

## Rust title, run 2, 2026-12-22: 0 of 9 failed
- Guest memory works the title's way: 1 GB reserved with `ps5_vrange_reserve`, 88 MB placed at MEM1's
  and MEM2's offsets with `ps5_shm_map`, zeroed at first, written and read back. It stayed in place
  while the heap and screen tests ran.
- Budgets at start: 418 MB flexible, 12268 MB direct (the largest free piece). Heap, guest memory and
  the driver take direct memory.
- The screen test passed again at 60 frames a second.
The driver and the packaging are done. Next: FaceShip's own code.

## FaceShip as a title, no game in it (PPSA96402), run 1, 2026-12-22
- Ran its minute and closed without a crash: 3840x2160, about 600 submissions per log window.
- Seen by the player: the changing colour, left stick (white box), gyro, touchpad slide and right stick
  (pointer, red box), buttons, rumble. Sound not yet confirmed.
- The touchpad's click reached FaceShip (it hides the pointer) but the settings menu did not open: the
  menu's artwork is read from the game's files, and there are none here. Expected until step 5.
- FaceShip's own messages were missing from the log: Rust writes to descriptor 2, which
  `ps5_klog_capture_stderr` cannot redirect in a title. `title/output.c` now sends them to the system's
  log and to `/data/faceship/game.log`. Not yet run.

## FaceShip as a title, no game in it, run 2 (with `--fsr`), 2026-12-22
- 0 failed, clean close; FaceShip's messages now reach the log. Sound heard. 405 MB of the small budget free.
- FSR 3.1 (FaceShip's own passes) starts and runs: 2560x1440 enlarged to 3840x2160, no error. How it
  looks and its speed in the game are not known.
- 3600 of the test's pictures took 78 s, not 60, and its sound, tied to them, ran dry 520 times. The
  test gave its pictures no time to be shown at, which FaceShip's pacing goes by: thought to be the
  cause, to be checked with the mended test (times given, sound on its own clock, `frames.csv`).
- Square and triangle seemed dead: they are the remote's shake (the spin), which the test did not show.

## FaceShip as a title, no game in it, run 3 (mended test, `--fsr`), 2026-12-22
- 0 failed, clean close. Sound steady, no gaps. Square, triangle and shaking the controller all give the spin.
- `frames.csv`: 60 pictures a second shown steadily at 4K, about 3 ms of graphics work each (of 16.7).
- But 2400 game pictures took 51.7 s: only 45 of the 60 were new. Frame interpolation's extra pictures
  took the others' places on a 60 Hz screen. Now off by default on the PS5 (`crates/settings`); worth
  having back if 120 Hz output works. Not yet run.
- Titles PPSA99014 and PPSA96401 deleted from the console at the player's wish; `./driver.sh title` and
  `./title.sh test` make them again.

## FaceShip as a title, no game in it, run 4 (no pictures between), 2026-12-22
- 0 failed, clean close. 2400 game pictures in 40.04 s (59.94 a second, as they should be), each drawn once;
  no sound gaps. Full speed with FSR to 4K, with nothing but the test's boxes to draw.

## The real game (PPSA96402, SB4E01), first runs, 2026-12-22
- **It boots.** The game's own code starts, finds sound and controller and goes on through its screens; first
  picture after half a second. Run 1 drew at 3840x2160 with 4x MSAA, run 2 at 2560x1440 with FSR 3.1 to 4K.
- The settings menu opens now that the game's files are there, and its settings are kept (`settings.toml`).
- Its Restart failed: FaceShip starts a second copy of itself, which a title may not. It now asks the console to
  open the same title again (`title_restart` in `title/exit.c`). Not yet run.
- Speed, picture faults and saving: not yet known.
- Run 2 lasted 13 minutes, played by hand: no crash, "very smooth", picture and sound right by the player's
  account; about 40 frames a second in heavy scenes such as the opening with Bowser (FSR Quality to 4K). Cause not known.
- The player's HD texture pack, made by their PC's FaceShip (3401 textures, 1.6 GB, SB4E01), copied to
  `/data/faceship/hd/pack` with `./console.py <ip> hd <folder>`. Not yet run with it.
- Run with the HD textures: they load (3500 found), no crash; the menu's Restart now closes and opens the title
  again; Quit closes it cleanly. Graphics memory in use on the first screens: 1.9 of 8.6 GB.
- The timings of the played part were lost: the start after the Restart wrote over them. The run before's are
  now kept (`frames-before.csv`, `game-before.log`).
- Frame interpolation had been switched on in the menu: it holds the game back on this screen (run 3 of the
  test). The PS5 build now ignores that setting. HDR on: the driver offers no HDR format, so the picture stays SDR.
- Next run, with timings (2.5 minutes, HD textures, FSR Quality to 4K): outside fast-forward every second showed
  about 60 pictures, with 3 to 7 ms of graphics work each. Every slow second (37 to 52 shown) was one with
  FaceShip's fast-forward on (held L3, 4x, its default), which the player had taken for a sprint. Whether the
  opening with Bowser is slow without it is not certain: which scenes this run had is not known.

## 120 Hz, 2026-12-22
- The title declares it (`attribute3` 524352, as PS5_MarioGalaxy and PS5_Vulkan's own 120 Hz title do); the
  driver then takes 119.88 Hz if the TV does. `learn_screen` asks before the window is made. Only then does
  FaceShip draw its pictures between the game's (interpolated from the game's own movements, not guessed from
  the image as frame generation does; AMD's frame generation is a Windows file). At 59.94 Hz they stay off.
- Run 1: the driver takes 3840x2160 at 119.88 Hz. The settings menu is drawn at 120, play at 60: FaceShip gave up
  its pictures between at game frame 370 (6 ms a picture) and, unlike on Linux, never tried again. The PS5 build
  now does as Linux does (`pace_probes`). Not yet run.
- Graphics work for a picture in play (90 s, HD textures, FSR Quality to 4K): 4.9 ms usually, 7.4 at most;
  120 a second allows 8.3.
- Run 2: **120 in play**, "runs beautifully". 45 seconds long: 36 seconds of play at 120 shown for 60 game frames
  (none below, but the few with fast-forward), about 4 ms of graphics work a picture, no sound gaps, never
  gave up its pictures between. HD textures, FSR Quality to 4K. Longer play at 120 not yet measured.

## HDR, 2026-12-22: refused, switched off for now

- The driver offers a second picture format, 10-bit HDR10 (`patches/ps5-mesa`): VideoOut's 0x8100070400000000, blue
  in the low bits, as wiliwili's PS5 port registers it. FaceShip's own HDR does the rest. If the console refuses it,
  the driver registers the buffers as SDR (wrong colours, but a picture) and says so in the log.
- Automatic max brightness is the console's own HDR adjustment (`sceSystemServiceGetHdrToneMapLuminance`).
- Reported by others with HDR: a base PS5 froze at times on closing a game with an extra display buffer.
- Run 1: `HDR10 framebuffers refused: 0x80290003`; the SDR fallback showed the 10-bit pixels as garish patches.
  Likely cause: `attribute` in param.json is 0. Others (EVO Player, Jelly5) got this same code until they set its bit
  0x20000000 (536870912), "supports HDR". Not yet tried here. The TV then stays in HDR for the whole session.
- Pictures took about 10 ms of graphics work instead of 4 (17-22 in some seconds), so play was at 60 or below.
  Remote Play was in use too, so which of the two costs it is not known. 120 needs under 8.3.
- The console's HDR adjustment says 3095 nits for a small part and for the whole picture.
- `hdr = false` set in the console's `settings.toml`; the build stays (its SDR path is as before, not re-run).
- The bit is set (`attribute` 536870912) and HDR switched on again, for run 2. Then compare the timings, without streaming; if HDR itself costs it, try FSR Balanced.
- Correction: a one-minute run with HDR off (same build) was as slow, 12-17 ms a picture, falling to 60 by turns. So HDR
  is not what costs it. Suspects: streaming to the PC, or this driver build (only the screen code differs, but a new
  build throws away the compiled shaders). To be told apart by a run on the TV with no streaming.
- Run 2, with the bit set: **the console takes the HDR10 framebuffers** (3840x2160, 119.88 Hz). How it looks on the TV:
  waiting for the owner's word.
- Speed in HDR: about 40 seconds of play at 120 shown for 60 game frames, about 5 ms of graphics work a picture (SDR:
  4). Before that, 7-10 ms a picture on the title and in the settings menu (89-120 shown there) and three drops to 60 in the first seconds
  of play; one more drop at the end. So the last two runs' 10-17 ms is not HDR's cost; its cause is not proven.
- The owner on run 2: "hdr works great, everything runs good", 120 in play; the menu still shows 60.
- **Mario's shadow stuttered slightly under him** at 120. Cause, from frames recorded on the PC (`SB4_RECORD`): his shadow
  is laid on the ground in pieces the game cuts anew each frame, and `interpolate.rs` told pieces apart by their size. One of
  another size had no partner, so the in-between picture had its shadow where the later frame has it. In 15 of 24 pairs of
  frames, running and jumping, some were so (37 of 472 pieces). Now such a piece takes its place from a like one laying the
  same picture (`same_picture_laid`): 0 of 472. 265 tests pass.
  **On the console it still stutters** (the owner, 2026-12-22: "still stutters but its fine"), so this was not the whole
  cause, or not the one seen. Left there by the owner's choice. Not looked into: his limbs that move too far to be blended
  ("jumped") in the picture his shadow is made from, and pictures shown unevenly.

## The Windows-built game, 2026-12-22 (run 12)
- Built and sent by `FaceShip-PS5-Installer.exe`: runs on the console, "everything is perfect", but at 60, not 120.
- Cause, from the console's log: the console took 119.88 Hz with VRR (this TV: 48 to 120 Hz). The driver then timed the
  vblanks, before any flip, got 20.87 ms (48 Hz, the bottom of the range) and went back to 59.94 Hz. The Windows build is
  not to blame: any start could meet it. `patches/ps5-mesa/0002-vrr-idle.patch` takes a period over 17.5 ms as VRR idling;
  a display really stuck at 60 Hz (16.7 ms) is still sent back. Not yet run.
- (Runs 13 and 14: not mentioned again at 120.) "Square to spin or a shake drops the fps by 10": the timing log has no lost game frames, but bursts in which pictures
  finish 2 ms and 31 ms apart by turns (16 seconds of 511); none in run 11 at 120 Hz. To be looked at again at 120.
- Run 13, with 0002-vrr-idle: 119.88 Hz taken, though the screen idled at 48 Hz again. In play it went between 120 and 60.
- Cause: FaceShip's own rule for giving up the pictures between (`Pace::keep_up`) took every picture for the dearest kind.
  A game frame's pictures took 14 ms of 16.7 (6.3 twice and 1.6 for the one drawn unshown, or 6.1 and 3.4), counted as 18.9.
  Hardly any came late before most drops. On the PS5 each kind now counts by its own cost (`Pace::costs`), given up over 97%.
  Replaying run 13 through it: 14 of 17 drops go; the three in the heavy start (10 to 17 ms a picture) stay. Not yet run.
- The title and menus at the start are truly at 60: 17 ms a picture on the card in the first seconds. Not looked into.
- Run 14, with the new count: **"works beautifully, steady 120 fps"**. From second 53 on, no drop by the rule until the game was
  closed (239 s), besides a few single seconds at 60 to 110. Before that it was at 60 for seconds 3 to 8 and 21 to 51:
  10.6 to 12.7 ms a picture, really too much for 120. Which scenes those were is not known (likely the title and menus).
- Saves load after the game is closed and opened again. The home screen shows the icon and background made from the disc, once
  the tile was deleted and ShadowMountPlus had added it again; `/data/faceship` was left as it was.

## Building the game on the console: may a title make code, and is simple code fast enough? (2026-12-22)
- `./title.sh code` (PPSA96403): a title can make memory runnable and run its own code there: flexible memory
  (`sceKernelMapNamedFlexibleMemory`, then `sceKernelMprotect` to read and run), and direct memory the same way, 64 KB
  and 96 MB each. Asking for runnable memory at once gives memory that faults; the system's JIT memory is refused (0x80020001).
- A title can write a program file in /app0, but opening one by `sceSystemServiceLoadExec("/app0/made.bin")` is not shown to
  work: what opened was the unchanged program. Replacing eboot.bin itself was not tried.
- Speed: the game's code built with every guest instruction kept apart (nothing remembered between them), as a simple
  converter would make it, against the usual build. The same level for about 2.5 minutes each, speeding up left out:
  the game thread's time per frame, median 10.2 ms usual, 10.5 ms simple; 99%: 15.0 and 16.4 ms; over 16.7 ms: 0.12% and
  0.50% of frames. Both at 120. It is LLVM's work held back, not a real converter, which may be slower.
- The controller's speaker opens (port type 4, mono) with no error. Not yet heard on the controller itself.

## The game's code made on the console, 2026-12-22

`./title.sh converted` (PPSA96405), five minutes of play: "runs perfectly". The program holds nothing of the game; it made
all 50,014 functions from `/data/faceship/extracted/sys/main.dol` in 0.49 s (52.8 MB, in direct memory) and closed cleanly.

The game's thread, fast-forward left out (another stretch of play than the others', so not a strict comparison):

| Code | Median | 90% | 99% | Over 16.7 ms |
|---|---|---|---|---|
| Compiled by Rust (earlier) | 10.2 ms | 13.1 ms | 15.0 ms | 0.12% |
| Converted on the console | 10.0 ms | 13.5 ms | 18.8 ms | 1.43% |

200 of its 236 late frames are in one stretch of ten seconds, about 250 s in; without it, some 0.2%. What was on
the screen then is not known, nor whether compiled code is late there too.

## From a disc image to the game with no PC, 2026-12-22

PPSA96405 with only the player's `.rvz` (American version, 1.23 GB, Zstandard) in its folder: "everything looks perfect".

- The first start unpacked it in 285.8 s, showing how far it was, then opened the title again by itself.
- The second made the game's code in 0.49 s and started the game. About a minute was played; it closed cleanly.
- All 3,946 unpacked files have the sizes of a PC's extraction; the 72 whose contents were compared are the same.
- The game's thread, fast-forward left out: median 12.2 ms, 99% 14.3 ms, 0.32% over 16.7 ms (3,467 frames).

Not tried: an image on a USB drive, a full disk, the messages for a wrong or missing image.

The version made to be shared (`./title.sh share`), as PPSA96402 over a usual installation, 2026-12-22: "everything looks great".
It took up the usual saves, settings and 3,500 HD textures; code made in 0.49 s; closed cleanly. 35 s long: the game's thread
median 10.5 ms, 99% 14.8 ms, 0.68% over 16.7 ms. Its first start with no unpacked game was run only as PPSA96405.

## A title that updates itself, 2026-12-22

`./title.sh update` (PPSA96406), run 1:

- A title can put another program in the place of its own `/app0/eboot.bin` while it runs (two renames), and
  `sceSystemServiceLoadExec("/app0/eboot.bin")` then opens the new one. Putting the earlier one back works the same way.
- `getaddrinfo` finds no names in a title; the system's `sceNetResolverStartNtoa` does, in under 0.1 s.
- The first request, made through Rust's std, was refused: "Permission denied" (13). It is not the connection: see run 2.

Run 2 crashed, but told more:

- A plain `socket` and `connect` to GitHub are allowed, and so are `sceNetSocket` and `sceNetConnect`.
- The crash: `sceRandomGetRandomNumber`. libSceRandom links but is not loaded for a title, so the call jumped to address 0.
  The random numbers now come from the kernel (`sysctl`, KERN_ARND).

Run 3: the kernel's random numbers work, 64 bytes a call. The connection opened, then `sceNetSetsockopt` refused the time to
wait for an answer (0x80410116, "invalid"). The updater now asks without waiting, again and again, and keeps the time itself.

Run 4: **it works.** GitHub answered over a secure connection, 36.6 MB came in 7.1 s (5.1 MB/s) and its SHA-256 was right.
Sending and receiving by `sceNetSend`/`sceNetRecv` and by plain `send`/`recv` all work, waiting or not.

FaceShip itself now asks at its start when a newer version is out (`updates` in `ps5.rs`). Run on the console, from a copy that called
itself 1.2.9 and a folder there in GitHub's place: it offered 1.3.0, put it in place on X, opened it, and the game ran for 50 s with
the usual saves. 1.3.0 then asked the real GitHub, found no such file in release 1.2.0, and the game started as ever. Not yet run: a
whole update from GitHub itself, O (play, ask in a week), and the error screens.

## The PSVR2, 2026-12-23

`./title.sh vr` (PPSA96407), through PS5XR, on firmware 13.20: **it works.** The owner saw all of it: a colour to each eye,
the squares standing still in the room with depth, and it closed by itself. 5,004 pictures in 44.6 s (112 a second, the
headset at 120 Hz), none without tracking, the longest wait 18.5 ms. PS5XR recommends 3400x3468 an eye, its own work costs
2.2 to 2.6 ms of the graphics card a picture, and 1,016 MB of direct memory were in use as the session began. Both Sense controllers were found.

`./title.sh vrgame` (PPSA96408), FaceShip's own VR mode, run 1 (about 3 minutes): **it works**, all three views, with the Sense controllers' motion.
But slowly, by PS5XR's log: 45 pictures a second in the theater, 25 to 42 later on, ending in full dive at about 30. The graphics card took 11 to 12 ms
a picture in the theater (and PS5XR 4 more), 27 all round, at 3400x3468 an eye with 8x MSAA. Run 2: "super smooth now, everything works amazing". 2380x2428,
at most 4x MSAA, a small panel picture all round, and a picture on every second refresh of 120 Hz, as the game makes 60 a second.
By the log, 2 min 50 s: mostly 58 to 60 a second in all three views; the card 9 to 12 ms a picture all round and 7 in the theater
(PS5XR 1.3 to 2.8 more). Two stretches at 46 to 48: the first 10 to 15 s, and about 20 s in the first-person view.
The left Sense's Create opens the settings menu (both sticks held do too). It uses the usual title's
folder. PS5XR's log is `/data/faceship/headset.log`.

`./title.sh both` (PPSA96409), one title for the TV and the headset: "both work beautifully". `attribute3` is the VR title's without 0x800
("for the headset only"), and VR mode in the settings, followed by Restart Game, chooses.
By the logs: it reopened itself four times, between the TV and the headset, and PS5XR shut down cleanly both times. The TV still had
3840x2160 at 119.88 Hz with HDR10; the headset 59 to 60 a second after the first 15 s. Opening it with the headset off is not known to be tried.

Version 1.4.0 (`./title.sh share`, PPSA96402, put over 1.3.0): "all works". VR mode is in the usual FaceShip (`title.sh game` and `share`),
in place of `title.sh both`. PS5XR's settings are in `title/headset.c`. By the logs, 3 min 25 s:

- Four starts, going to the headset and back by Restart Game, then closed from the PS5's menu; no error recorded. The TV had 3840x2160 at 119.88 Hz with HDR10.
- The headset was found without the tile being added again, though `/user/appmeta` still had 1.3.0's param.json: the console
  goes by the folder's own.
- The first time in the headset (1 min 50 s) 13 of 18 readings were 41 to 57 a second, the last five 59 to 60. PS5XR sent 3392x3456 an eye; it
  learns from each run (`/app0/ps5xr-output.txt`), sent 1984x2048 the second time, and that held 60 for its 22 s. An idea for later: begin lower.
- Not tried: an update from GitHub itself.

1.4.0 with VR mode on and the headset off, tried after it was published: the PS5 says VR is needed, and the game goes on behind that message. `sceHmd2Open`
succeeds for a headset that is off; only the status in its device information says so (2, where a ready one has 0). 1.4.1 asks for that
(`title_headset_ready` in `title/headset.c`), ends PS5XR and plays on the TV, with a notification.
Run with the headset off: it opens on the TV, 3840x2160 at 119.88 Hz with HDR10, first picture after 0.45 s, and closes cleanly.
With the headset on it opens in VR as before (status 0; 71 s, 52 to 60 pictures a second), closes cleanly, and the next start with it off is on the TV again.
