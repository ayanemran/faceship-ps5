FaceShip for PS5, version @VERSION@: Super Mario Galaxy 2 made on your PS5, from your own copy, with no PC program.

No game files are in here. You need your own copy of the game: the American version (SB4E01), as an .rvz.
Dolphin makes an .rvz from other kinds of image: right-click the game, Convert File, RVZ.

You also need a jailbroken PS5 with kstuff-lite and ShadowMountPlus running, and about 2 GB free, besides the .rvz.
Tested on one PS5, firmware 13.20.

1. Copy the folder PPSA96402 to /data/homebrew on the PS5.
2. Copy your .rvz to /data/faceship on the PS5 (make that folder if it is not there).
3. Open FaceShip from the home screen. The first time, it unpacks your copy: about 5 minutes. Leave it open.
   Then it opens again by itself and the game starts. The .rvz can be deleted after that.

If you already have FaceShip from the PC installer, this takes its place and keeps your saves, settings and textures.
They are all in /data/faceship.

HD textures cannot be made on the PS5 yet. If FaceShip on a PC has made them, copy its folder hd/pack to
/data/faceship/hd/pack, and they are used from the next start.

When a newer version is out, FaceShip asks as it starts: X downloads it from this project's GitHub page and puts it in place, O
plays and asks again in a week. It sends nothing about you. To never look, put --no-updates in /data/faceship/options.txt.

To play on a PSVR2 that is set up on your PS5: save, turn the headset on, press the touchpad, open VR, switch VR mode on and choose
Restart Game. The left Sense controller's Create opens the same settings; switch VR mode off there to go back to the TV. If the headset
is not found after an update from before 1.4.0, delete FaceShip's tile on the home screen and let ShadowMountPlus add it again.

The touchpad opens the settings. The log is /data/faceship/game.log.

Please do not share your .rvz or the folder /data/faceship: they hold the game.

Free software under the GNU General Public License, version 3 or later, with no warranty. The texts are in licenses.
The source and how to build it: https://github.com/ayanemran/faceship-ps5
A fan project, not made, approved or supported by Nintendo, Sony or the FaceShip project.
