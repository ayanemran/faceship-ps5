# FaceShip for PS5

Play **Super Mario Galaxy 2** as a native PS5 homebrew game, made from your own copy: on the PS5 itself, or on your PC.

This is a port of [FaceShip](https://github.com/tangerineturtle1/Faceship), which turns the Wii game's code into a real
program instead of emulating it. The PS5 version draws through [PS5_Vulkan](https://github.com/mihawk-99/PS5_Vulkan).

**Already have FaceShip on your PC?** You can build straight from it: the installer uses the game files it has already
extracted, and its HD textures if you made them. You do not need the disc image again.

**No game files are included here, and none may be asked for or shared here.** You need your own copy of the game.

## What works
Tested on one PS5 (firmware 13.20) with the USA version:
- 4K with FSR 3.1 upscaling, and HDR10
- 120 fps in play on a TV that takes 4K at 120 Hz (the menus at the start run at 60), otherwise 60 fps
- HD textures, made on your own PC
- DualSense: motion aiming, rumble and touchpad
- PSVR2: a switch in the game's settings, with three views and the Sense controllers' motion (see [Playing in VR](#playing-in-vr))

## Two ways to install it
| | On the PS5 alone | With a PC |
|---|---|---|
| File on the Releases page | `FaceShip-PS5-<version>.zip` | `FaceShip-PS5-Installer` for Windows or Linux |
| You bring | your own American copy (SB4E01) as an `.rvz` | your own copy, or a PC with FaceShip set up |
| HD textures | only if a PC has made them | made by the installer |
| Home screen picture | a plain one | from your own copy |
| Updates | asks when it opens on the PS5 | in the installer, then Build |

Both use the same folder on the PS5, so you can change from one to the other and keep your saves.

## Install on the PS5 alone
You need the jailbroken PS5 described below, and about 2 GB free besides the `.rvz`.

1. Download `FaceShip-PS5-<version>.zip` from the Releases page, unpack it, and copy its folder `PPSA96402` to `/data/homebrew` on
   the PS5.
2. Copy your `.rvz` to `/data/faceship` on the PS5 (make that folder if it is not there).
3. Open FaceShip from the home screen. The first time it unpacks your copy, which takes about 5 minutes. Then the game starts. The
   `.rvz` can be deleted after that.

The zip holds no game code or files: each time it opens, FaceShip makes the game's code from your copy, in about half a second.
To use HD textures a PC has made, copy its folder `hd/pack` to `/data/faceship/hd/pack`.

## What you need
- A **jailbroken PS5** with kstuff-lite, ShadowMountPlus and ftpsrv running. This project does not jailbreak a console, and it
  does not change its firmware or system files.
- For the installer, a **Windows or Linux PC** (64-bit Intel or AMD) with about 5 GB free (more with HD textures) and an internet connection for the first build.
- **Your own copy of the game**: an RVZ disc image, or a PC with FaceShip already set up. Dolphin makes an RVZ from other kinds
  of image: right-click the game, Convert File, RVZ.

## Install with a PC
1. Download `FaceShip-PS5-Installer.exe` from the Releases page and open it. Windows may say the publisher is unknown, because
   the program is not signed: choose More info, then Run anyway.
   On **Linux**, download `FaceShip-PS5-Installer.AppImage` instead, allow it to run (Properties, Executable, or
   `chmod +x FaceShip-PS5-Installer.AppImage`) and open it. The page opens in your browser. It needs glibc 2.35 or later, which
   Ubuntu 22.04, Debian 12, Fedora 36, SteamOS 3.5 and newer ones have.
2. Choose your copy of the game: **FaceShip is already on this PC** (then pick the folder FaceShip is in), or your disc image.
   Then choose whether you want HD textures. With a graphics card the installer can make them; a fast
   one takes about 50 minutes.
3. Type your PS5's address (Settings, Network, View Connection Status) and press **Build**. The first build takes a few
   minutes, later ones much less.
4. Start FaceShip from the PS5's home screen. Its icon and background are made from your own copy of the game too.

Close the game on the PS5 before you build again. Leave the address empty to build only: the finished game is then in
`%LOCALAPPDATA%\FaceShip-PS5\PPSA96402`, to be copied to `/data/homebrew` on the console. Everything the installer keeps is in
`%LOCALAPPDATA%\FaceShip-PS5` (on Linux `~/.local/share/faceship-ps5`), which you can delete at any time.

## Updates
From version 1.1.0 the installer looks for a newer version when it opens. Press **Update**, then **Build** to send the new game to
your PS5; your saves are kept. (Version 1.0.0 cannot do this: download the installer again once.)

The version that needs no PC looks for a newer one each time it opens on the PS5, and asks: X updates, O plays and asks again in a
week. It checks the download before it uses it. To never look, put `--no-updates` in `/data/faceship/options.txt`. If a new version
does not start, copy an earlier zip's `PPSA96402` folder over it; your saves are kept.

New FaceShip releases are not passed on by themselves: each is built and tried on a PS5 first, then released here. If one gives you
trouble, open an issue; the earlier ones stay on the Releases page.

Please do not share the finished game: it is made from your disc.

## In the game
- Pressing the touchpad opens FaceShip's settings.
- Your saves, settings and textures are in `/data/faceship` on the PS5.
- For 120 fps, set 120 Hz Output to Automatic in the PS5's Screen and Video settings.

## Playing in VR
For a PSVR2 that is already set up on your PS5. VR is off until you switch it on, and FaceShip plays on the TV as ever without it.

1. Save your game: starting again loses what you did since the last save.
2. Turn the headset on. In FaceShip's settings (touchpad), open **VR**, switch **VR mode** on and choose **Restart Game**.
3. To go back to the TV, switch it off in the same place and choose **Restart Game**.

**VR view** in the same menu has three: Theater (the game on a big screen in front of you), Immersive (the game's world all around you, seen from
its own camera) and First person (from Mario's eyes). They change at once. The moving camera of the last two can make you feel unwell: begin with
Theater, and stop if it does.

| Sense controllers | |
|---|---|
| Create (left) | opens and closes the settings; so does holding both sticks in for a second |
| Options (right), or Triangle | pause |
| Create or Options, held for a second | puts the view in front of you again |

The headset runs at 120 Hz with 60 pictures a second, which is the game's own speed. HDR and the 120 fps of the TV are not used there. If the headset
is off or cannot be used, the game should open on the TV, but that has not been tried yet. If it does not open, turn the headset on, or
change `enabled = true` to `enabled = false` under `[vr]` in `/data/faceship/settings.toml`. `/data/faceship/headset.log` says more.

If you had FaceShip before version 1.4.0 and the headset is not found, delete FaceShip's tile on the home screen and let ShadowMountPlus add it again:
the PS5 may still have the old title's settings.

## If the icon is old
If the home screen still shows an older icon after an update, delete FaceShip's tile there and let ShadowMountPlus add it
again. Your saves are kept: they are in `/data/faceship`.

## Known limits
- The European and Japanese versions have not been tried on a PS5.
- Very heavy scenes can drop to 60 fps for some seconds. Mario's shadow can stutter slightly under him at 120 fps.
- VR has been tried on one PS5 (firmware 13.20) with one PSVR2. The first time in VR can run at about 45 pictures
  a second for a minute or more; it adjusts itself for the next start. Heavy scenes can drop too.
- DLSS, XeSS, FSR 4 and path tracing are not in the PS5 version.

If something goes wrong, the installer's Details show its log, and `/data/faceship/game.log` is the game's. Look through a log for
anything private before you post it.

## Building from source
On Ubuntu 24.04 (or WSL): `./install.sh` opens the same page in a browser and builds everything from source, the graphics
driver included. By hand, after `./setup.sh`, `./driver.sh setup` and `./driver.sh release`:

```bash
cd work/Faceship
cargo +1.97.0 build --release --ignore-rust-version -p sb4
target/release/sb4 extract "<your disc image>" --out extracted
target/release/sb4 recompile extracted
cd ../..
./title.sh game
```

`./title.sh share` and `./share.sh` make the version that needs no PC (its converter is in [converter](converter/README.md)).
`./windows/make-exe.sh`, after both `title.sh` lines, makes the Windows installer, and `./linux/make-app.sh` the Linux one.
What was measured on the console is in [CONSOLE-RESULTS.md](CONSOLE-RESULTS.md).

## Licence and credits
GNU General Public License, version 3 or (at your option) any later version: see [LICENSE](LICENSE). The work this port stands on,
and its licences, are in [CREDITS.md](CREDITS.md).

This is a fan project. It is not made, approved or supported by Nintendo, Sony or the FaceShip project. Super Mario Galaxy 2 and
its characters belong to Nintendo; PlayStation, PS5 and DualSense are Sony's trademarks.
