# Credits

This port only connects other people's work to the PS5. Thank you to:

| Project | What it does here | Licence |
|---|---|---|
| [FaceShip](https://github.com/tangerineturtle1/Faceship) | The game itself: the recompiler, renderer, sound, input and settings | GPL-3.0-or-later |
| [PS5_Vulkan](https://github.com/mihawk-99/PS5_Vulkan), Mihawk-99 | Vulkan on the PS5, the tool that makes and signs the program, `libc.prx` | GPL-3.0-or-later |
| ps5-native-app-boilerplate, BlackBearReloaded | What PS5_Vulkan's title code began from | GPL-3.0-or-later |
| [Mesa](https://mesa3d.org) (RADV), through [PS5_Mesa](https://github.com/mihawk-99/PS5_Mesa) | The graphics driver | MIT, and others named in its files |
| [ps5-payload-sdk](https://github.com/ps5-payload-dev/sdk), through [PS5_PayloadSDK](https://github.com/mihawk-99/PS5_PayloadSDK) | The PS5 toolchain and libraries | GPL-3.0-or-later |
| [PS5_MarioGalaxy](https://github.com/griches/PS5_MarioGalaxy) | Showed how a game like this is packaged as a title | GPL-3.0 |
| PS5XR, from [Ghost-VR](https://github.com/theghostonline1/Ghost-VR), theghostonline | OpenXR on the PSVR2: finds the headset and its controllers, and shows FaceShip's pictures in it | GPL-3.0-or-later, and others named in its `THIRD_PARTY_NOTICES.md` |
| [LLVM](https://llvm.org) and [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) | Compiler, linker and C++ libraries | Apache-2.0 with LLVM exception |
| [AMD FidelityFX](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK) | FSR 3.1, as FaceShip's own shader passes | MIT |
| [ISPC Texture Compressor](https://github.com/GameTechDev/ISPCTextureCompressor), Intel | Compresses the HD textures | MIT |
| zlib, bzip2, XZ Utils (liblzma) | Compression | zlib, bzip2, 0BSD |
| [AppImage runtime](https://github.com/AppImage/type2-runtime), with musl, libfuse and squashfuse | Opens the Linux installer | MIT, LGPL-2.1 (libfuse) and BSD |
| GNU C library and GCC start files | Link the Linux build's own helpers | LGPL-2.1 with exception, GPL-3.0 with exception |
| [Rust](https://www.rust-lang.org) and its crates | The language, and libraries | MIT or Apache-2.0, mostly |

The PS5 port was written with Claude Code.

## The source of the installer's parts
`FaceShip-PS5-Installer.exe` and `FaceShip-PS5-Installer.AppImage` hold FaceShip's source with this kit's patch, and programs built from open source.
The version that makes the game on the PS5 itself (`FaceShip-PS5-<version>.zip`) is one of those programs, with this kit's `converter`:
- FaceShip, commit `3aef36597dd2618f7b76915c980397f8a84993f1`, with `patches/faceship-0001-ps5.patch`
- PS5_Vulkan, commit `7f492b4c6f67a4e8c8c67a4272cfeef22abea9cc`, with `patches/ps5-vulkan`
- PS5_Mesa, commit `1ba9874f478657ccf6da72ce55f0260164cc0bd0`, with `patches/ps5-mesa`
- Ghost-VR's `pc/ps5xr` and `core`, commit `ac43ba25a98b247ce6227ee48f4a09af54a3dbd6`, unchanged
- PS5_PayloadSDK, at the commit PS5_Vulkan's `tools/setup-native-dependencies.sh` names

`driver.sh`, `title.sh`, `share.sh`, `windows/make-exe.sh` and `linux/make-app.sh` build them again. The licence texts are in the installer's folder,
`kit\licenses`, once it has run. Nothing in it comes from Nintendo or Sony, nor from anyone's disc.
