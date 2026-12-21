# FaceShip

> **FaceShip Archipelago** is a fork of [tangerineturtle1/Faceship](https://github.com/tangerineturtle1/Faceship) that adds
> [Archipelago](https://archipelago.gg) multiworld support for Super Mario Galaxy 2 (an in-game client, an APWorld and an
> in-game tracker). It was made with Claude. See [docs/ARCHIPELAGO.md](docs/ARCHIPELAGO.md). Its releases carry the
> APWorld and the Windows setup program; the launcher updates from this repository.


A static recompilation, in Rust, of the USA release of a Wii game (game ID `SB4E01`), with a
Vulkan renderer and its own launcher. Every PowerPC function in the game's executable is
translated ahead of time into Rust and runs natively against a Rust reimplementation of the
console: no emulator core, no interpreter, no JIT.

**Version 1.0.0.** Windows is the main platform, and the one the game has been played on. The
Linux and macOS ports are experimental: they build, but the game has not yet been run on a Linux
PC with a GPU or on a Mac.

## What it does

- **The whole game.** Every one of the 250 missions and the eight world maps has been visited on
  Windows, with the game's music and sound (the Wii Remote speaker's sounds come from the PC's
  speakers), its three languages (English, French, Spanish) and its saves.
- **Any screen.** Any aspect ratio (16:9, 21:9, 32:9 or custom) with the 3D view widened, not
  stretched, and the menus covering the whole width. Windowed, borderless or exclusive
  fullscreen, on any screen.
- **Any frame rate.** The game keeps its own 60 ticks a second, and frames are drawn between them,
  uncapped or up to a cap, so the picture moves at your screen's rate.
- **Graphics.** Vulkan, MSAA, an internal resolution from 480p to 4320p, native HDR (HDR10 and
  scRGB) with a calibration screen, and on Windows the upscalers NVIDIA DLSS (with Ray
  Reconstruction and frame generation), AMD FSR 3 (with frame generation) and Intel XeSS. NVIDIA
  Reflex on Windows, and on Linux where NVIDIA's driver offers it. On macOS, HDR through EDR and a
  Low latency mode (experimental).
- **Path tracing.** The whole game can be path traced: light, shadows, light from around and
  reflections, on any GPU with Vulkan ray tracing. NVIDIA cards can use DLSS Ray Reconstruction
  as the denoiser; other cards use the port's own.
- **HD textures.** An optional pack of the game's own textures upscaled 4x per side, made on your
  PC from your game files. Texture packs in the Dolphin emulator's format work too, and the
  game can dump its textures to make one.
- **Controls.** Keyboard and mouse, XInput gamepads, and PlayStation and Switch pads through SDL 3
  (pointing by turning the pad or by its touchpad, a shake for the spin, vibration). Every action
  can be rebound, with button prompts for the pad in use. A second player can join on a second
  pad, the mouse or a VR headset's controllers (Co-Star Mode).
- **In the game.** A settings menu (F2) with every option, a real pause, fast-forward, text speed,
  saves kept with backups, and crash reports that are kept.
- **VR.** A theater mode through OpenXR: the game on a big screen in a room of its own.
- **The launcher.** Dressed in the game's own graphics, music and sounds (read from your files
  at run time), with every setting, the controls, the game files, the saves and updates.

Left out on purpose: the Wii Remote wrist-strap warning at boot and the HOME menu, which a PC game
has no use for.

## Platforms

| | Windows 10 and 11, x64 | Linux, x86-64 (experimental) | macOS, Apple Silicon (experimental) |
|---|---|---|---|
| Where it stands | played through | builds and passes its tests; the game runs headless; not yet run with a window and a GPU | the tools build; built and run with a stand-in for the game's code; the full game not yet run on a Mac |
| Setup program | run from a disc's files to a built launcher | run up to the build, under WSL | built on GitHub; not yet run |
| Path tracing | yes | with the port's own denoiser; not yet seen on a Linux GPU | no (MoltenVK has no ray tracing) |
| DLSS, FSR 3, XeSS, frame generation | yes | no | no |
| NVIDIA Reflex | yes | where NVIDIA's driver offers it | a Low latency mode in its place |
| HDR | yes | KDE Plasma 6 on Wayland, or gamescope | through EDR, on screens that have it |
| HD texture pack builder | yes | not yet tried (`sb4 build --no-hd` leaves it out) | through Metal; not yet tried |
| VR | yes | not tried with a headset | no |

The game needs a GPU with Vulkan 1.3: on macOS through MoltenVK. The launcher draws with Vulkan
on Windows and Linux, and with Metal on macOS.

## Bring your own game

This repository and its releases hold no game code, data, assets or console keys. The game's
program is made on your PC from your own copy of the game, so it is never in a release. The
launcher's look and sound also come from your game files, read at run time.

You need your own copy of the game, extracted to a folder: `extracted/` in the checkout. Either
let the tools do it:

```
target/release/sb4 extract <disc image> --out extracted
```

or let the setup program do it (see [Installing](#installing)), or use the launcher's Extract
Disc, or Dolphin (right-click the game, Properties, Filesystem, Extract Entire Disc). WIA and RVZ
images need nothing else. WBFS, ISO and CISO images are encrypted: they also need the Wii's
common key, which you supply as a file with `--common-key <file>` (the setup program looks for a
small file with "key" in its name beside the image or itself, checks it against the disc, and
otherwise asks for it).

The recompiler reads the extracted folder and generates the game's code into `game/code`. That
folder, the extracted files, saves (`game/nand`), the HD pack and build output are all
git-ignored and stay on your machine.

## Installing

The simplest way is the setup program, one file that does everything. From the repository's
Releases page, download the one for your system:

- Windows 10 and 11: `FaceShip-Setup-v1.0.0-windows-x64.exe`
- Linux, x86-64 (experimental): `FaceShip-Setup-v1.0.0-linux-x86_64`
- macOS, Apple Silicon (experimental): `FaceShip-Setup-v1.0.0-macos-arm64`

Put your disc image (or extracted game folder) beside it, or leave it in your Downloads, Desktop
or Documents folder, and start it:

- **Windows:** double-click it. It is not signed, so Windows may say "Windows protected your
  PC": choose More info, then Run anyway.
- **Linux:** allow it to run as a program (in the file manager's Properties, or
  `chmod +x FaceShip-Setup-v1.0.0-linux-x86_64` in a terminal), then double-click it or start it
  from a terminal. Its window needs Vulkan; where none can open, it asks in a terminal instead.
- **macOS:** it is not signed, so start it from Terminal, in the folder it was downloaded to:
  `xattr -d com.apple.quarantine FaceShip-Setup-v1.0.0-macos-arm64`, then
  `chmod +x FaceShip-Setup-v1.0.0-macos-arm64` and `./FaceShip-Setup-v1.0.0-macos-arm64`.

A small window opens, with everything on one page: your game (found by itself, or chosen with
a button or dropped on the window), the Wii's common key if your image is encrypted, where
FaceShip goes (a `FaceShip` folder in your home folder, unless you choose another), the optional
parts (see [Building](#building)), and on Windows the desktop and Start menu shortcuts. It says
what it installs first and how much room it needs. Press Install, and it works on its own,
showing how far it has got:

1. It installs what building needs where it is missing: Rust (from rust-lang.org, checked
   against its checksum, and added to your PATH); on Windows, Microsoft's C++ build tools
   (through winget, about 5 GB); on Linux, the system's packages (the desktop asks for your
   password); on macOS, Homebrew's packages.
2. It unpacks FaceShip's source, which it carries, into its folder.
3. It extracts your game into `extracted/` there.
4. It builds the launcher and the game from your game's files, as `sb4 build` does.
5. It adds the shortcuts. Then Play starts the launcher.

What it printed is kept in `setup-log.txt` in FaceShip's folder.

What each system needs first:

- **Windows:** nothing; the setup program installs the rest.
- **Linux:** SDL 3.2 or newer, which Ubuntu 24.04 and older have no package of (see
  [Building on Linux](#building-on-linux)); without it the game builds but cannot start.
- **macOS:** [Homebrew](https://brew.sh). Where Apple's command line tools are missing, the setup
  program starts their install, which macOS does in a window of its own; then run it again.

The first time takes about 15 minutes on a recent PC: more when Rust or the build tools are
installed first, and about 50 minutes more on a fast GPU for the HD texture pack. Your game is
never downloaded; the internet is needed for Rust, the build's libraries and the optional parts.
If your image is encrypted and you have no key file, make an RVZ image of it with Dolphin (right-
click the game, Convert File), which needs none.

To update, run a newer setup program: it offers the folder it used last, and keeps your game's
files, your choices and the HD pack. To add or leave out an optional part, run it again and
change them. `SHA256SUMS.txt` on the release lists the programs' checksums. The setup program is
`sb4` with the release's source in it, so it takes `sb4`'s commands too, from a terminal:
`FaceShip-Setup-v1.0.0-windows-x64.exe setup <disc image> --out <folder>` asks its questions
there instead (`--common-key <file>`, `--no-shortcuts`, `--no-start`, `--yes` to agree to the
installs beforehand, and `sb4 build`'s options also work). On Windows it is a windowed program,
so start it with `start /wait` in cmd, or `Start-Process -Wait -NoNewWindow` in PowerShell, for
the terminal to wait for it.

Or clone the repository with git (or take the source of a release from its page) and build it
as [Building](#building) says. In a checkout, `target/release/sb4 setup` does all of the above
but the unpacking, with the checkout's own source. The launcher's updates need a git checkout:
they fetch the new source and build it from your game files (see [Updates](#updates)).

## Building

Windows (or macOS: see [macOS](#macos); or x86-64 Linux: see
[Building on Linux](#building-on-linux)), a Vulkan 1.3 GPU and a recent stable Rust
([rustup](https://rustup.rs); on Windows with the Visual Studio Build Tools' C++ workload, which
rustup offers to install).

```
cargo build --release -p sb4                      # the tools
target/release/sb4 build                          # everything, from extracted/
```

`sb4 build` recompiles the game's code into `game/code`, builds the launcher
(`target/release/sb4-launcher.exe`) and the game (`game/target/release/sb4-game.exe`) with their
icons from your game's files (the ship for the launcher, the save file's icon for the game), and
fetches what you chose of the optional parts below. Each step skips what is already up to date,
and the launcher and the game build side by side (`--sequential` builds one at a time).
At the end it lists what was installed, what was not, and how to add it. The first build takes
a few minutes for the programs, and about 50 minutes more on a fast GPU if you choose the HD pack.

**Optional parts.** Each is your choice: `--hd` or `--no-hd` for the HD texture pack, `--dlss`,
`--fsr` and `--xess` (or `--no-...`) for the upscaler kits. The first build on a terminal asks
once what each is for, how long or how big, and its default (DLSS only where there is an NVIDIA
card); a build with no terminal asks nothing and takes the defaults. The choice is kept in
`hd/choices.txt` for the next build and for the launcher's updates, whose Updates screen has the
HD texture pack and NVIDIA DLSS as rows. Turning a part off never removes what is built or
fetched: a finished pack stays in use, and turning it on again goes on where it stopped.
`sb4 build --dry-run` says what would be built.

**Upscaler kits.** Each is its maker's own program, fetched from the maker's release page into
`hd/kits` (never into the repository), checked against a pinned hash, and optional: AMD FSR
(73 MB; upscaling and frame generation, any graphics card), Intel XeSS (77 MB; any graphics card),
and NVIDIA DLSS (276 MB; the Streamline kit with Ray Reconstruction, frame generation and Reflex;
GeForce RTX cards only). NVIDIA's programs come under NVIDIA's own licences, which are kept with
them in `hd/kits/dlss`, and while DLSS is on in the game, NVIDIA's driver updater runs at each
start and contacts NVIDIA. `sb4 kits --list` lists the kits; `sb4 kits <kit>` fetches one alone.

If the checkout is deep, the Windows linker can fail with `LNK1104` (paths over 260 characters):
`sb4 build` then points cargo's intermediate files at a short folder itself, and says when the
folder is too deep to build in at all. It also stops at once, saying what to do, when cargo or
the game files are missing, when the drive is too full, or when the launcher or the game is
still running.

**Gamepads.** Last, `sb4 build` puts `SDL3.dll` beside the game. It is from
[SDL](https://github.com/libsdl-org/SDL) 3.4.22, the official Windows release, downloaded once
into `sdl/` and checked against a pinned SHA-256, under the zlib licence. Through it, PlayStation
and Switch pads point by turning and by their touchpad, spin with a shake, and vibrate. If the
download fails, the build still finishes and those pads are read without these features;
`sb4 sdl` tries again on its own.

**HD texture pack** (optional, as above). Every texture stored in your game files (models, menus, HUD, fonts, effects)
upscaled 4x per side on your GPU by neural networks, with the game's own mipmaps rebuilt to
match, and compressed as BC7 into `hd/pack` (about 1.2 GB). The console's dither is taken out
of each texture first, so the networks do not redraw it as hatching; a copy takes strong lines
from one faithful network and finer detail only where every network draws it, so what one of
them invents (cells on stone, strokes on bark) does not get in; it may sharpen only where the
original has an edge or grain to sharpen, so glows and gradients stay soft; and colour the
networks shifted is put back. No texture is left out for a bad copy: one the networks cannot
draw well gets a gentler copy or a plain smooth enlargement. Only textures of one colour, ones
whose copy would be the same picture, and any the review's list marks to be left as they are
(one the game reads as numbers, where a changed texel would change the effect; the list names
none at present) have no copy in the pack. Nor do the parts of Mii faces: they are kept in the
Mii library's own file, which the builder does not read, and put together while the game runs.
In the game a few more still show their originals: the hundred or so textures whose smaller
mip levels are painted to change with distance (cloud layers, lava, some grass), whose copies
are not finished, and any texture while a draw reads it as numbers and not as a picture (warp
maps, depth). The first build takes about 50 minutes on a fast GPU; `sb4 hd-pack` makes or finishes it alone and picks up where an interrupted
run stopped. The models' weights are downloaded once into `hd/models` and checked against a pinned
SHA-256. The game and the launcher both draw from the pack by default; Settings, Graphics, HD
textures turns it off for both. Like the rest of your game's files, the pack is git-ignored. Four models share
the work:
[4x-PBRify_UpscalerV4](https://github.com/Kim2091/Kim2091-Models) by Kim2091 (CC0), made for
material surfaces (rock, soil, wood, metal), and three of Venomalia's
[HDcube](https://github.com/Venomalia/HDcube) models, trained on GameCube and Wii textures:
4xHDcube3, the faithful one that draws strong lines (outlines, lettering, faces and eyes),
4xHDcubeDigital-A, a second faithful one, and 4xHDcube-Alpha for transparency and font letter
shapes, which keeps cut-out edges and text outlines smooth. `sb4 hd-pack --model <name>` picks
another surface model; `sb4-hd-pack build` also takes `--drawn-model`, `--agreeing-model` and
`--alpha-model`, and `tools/hd-pack/target/release/sb4-hd-pack models` lists them all.

By hand, the same steps are:

```
target/release/sb4 recompile extracted            # generates game/code from your files
target/release/sb4 hd-pack                        # the HD texture pack: hd/pack (optional)
target/release/sb4 kits fsr xess dlss             # the upscaler kits: hd/kits (optional)
cargo build --release -p sb4-launcher             # the launcher: target/release/sb4-launcher.exe
target/release/sb4-launcher --write-game-icon extracted game/app/icon.ico
target/release/sb4-launcher --write-icon extracted launcher/icon.ico
cargo build --release -p sb4-launcher             # the launcher again, now with its icon
cd game && cargo build --release                  # the game: game/target/release/sb4-game.exe
target/release/sb4 sdl                            # SDL3.dll beside the game (from the checkout)
```

### macOS

The macOS port is new. It was built and run on an Apple Silicon Mac with a stand-in for the
game's generated code, but the full game has not been run on one yet, so expect rough edges:
the app, HDR, Low latency, fullscreen modes and the GPU load below were tried with small test
programs and tests, not yet with the full game.
It needs an Apple Silicon Mac, a recent stable Rust and [Homebrew](https://brew.sh)'s Vulkan
loader and MoltenVK (which draws Vulkan through Metal). SDL 3 is optional, for gamepad motion,
touchpad and vibration. The setup program installs these; by hand:

```
brew install vulkan-loader molten-vk sdl3
cargo build --release -p sb4                      # the tools
target/release/sb4 build                          # everything, from extracted/
```

`sb4 build` on a Mac ends by making `target/release/FaceShip.app`: one app with the launcher and
the game, which plays on a Mac without Homebrew, because the Vulkan loader, MoltenVK and SDL are
copied into it. Start it by double-clicking it, or with `open target/release/FaceShip.app`.
`sb4 app` makes it again alone from the programs already built. Its icon is the ship from your
game files. It is signed ad hoc and not notarized, so on another Mac the first start needs
right-click, Open. It asks for the macOS the copied libraries were built for (Homebrew's, on the
Mac that builds it). It says it is a game, which is what macOS gives Game Mode to in fullscreen;
whether it does for the game the launcher starts has not been tried yet. Run
from the app, the game keeps its saves in `~/Library/Application Support/sb4-recomp/nand`, not
inside the app, and the launcher uses that folder too. An app left inside the checkout finds the
checkout for updates and the game files, and an update makes the app again. An app moved to
Applications uses the game folder the settings name, and says that updates need a checkout. The
programs also run on their own as before: `target/release/sb4-launcher` and
`game/target/release/sb4-game`, with their saves in `game/nand`.

`sb4 build` leaves out what is for Windows: the upscaler kits, which are Windows libraries (it
does not ask about them), and the programs' `.ico` icons. For gamepads it copies Homebrew's
`libSDL3.dylib` beside the game; without SDL installed it says `brew install sdl3` and goes on,
and the pads are read without motion, touchpad and vibration. `sb4 sdl` does that step alone.
`SB4_SDL3_PATH` names another SDL 3 library, and `SB4_VULKAN_LIB` another Vulkan loader. The HD
texture pack is made on the Mac's GPU through Metal, with the same models and the same checks.

**HDR** uses EDR, on a screen that can show it: a MacBook Pro's XDR display, a Pro Display XDR,
or an HDR monitor with High Dynamic Range turned on under System Settings, Displays. Elsewhere
the Display page says so and the game stays in SDR. The picture goes out as extended linear
sRGB, so there is no HDR format to choose. A Mac says no nits, so 203 nits stands for the white
of the Mac's own windows, which follows the brightness setting: an automatic paper white makes
the HUD as bright as that white, and 406 makes it twice as bright. In the game the peak is how
far above that white the screen reaches now, which is less the brighter the screen is set; the
launcher, which shows no HDR itself, says the most the screen can reach. Calibrate HDR works as
on Windows.

**Low latency** (Graphics, off by default) is the Mac's counterpart of NVIDIA Reflex: the screen
holds two frames and no more, and each frame starts as the one before reaches the screen, so
what you do shows sooner. It is for when the Mac keeps up with the screen; a frame that takes
longer than a refresh drops the rate a step (to 60 on a 120 Hz screen). With VSync off it keeps
one frame ahead of the screen. It needs a MoltenVK that can wait for a present, as Homebrew's
and the app's can. A Boost chosen on Windows is On here.

**Fullscreen** switches the monitor to the resolution and refresh rate you choose, as exclusive
fullscreen does on Windows (a ProMotion screen lists 120, 60, 50 and 48 Hz; Automatic keeps the
current rate). The monitor keeps that mode only while the game is in front: Cmd+Tab, Cmd+H,
leaving fullscreen (Ctrl+Cmd+F or the green button) and the game's end, even a crash, give the
desktop its mode back. Where the monitor lists no such mode the game plays borderless and says
so in its log. Borderless is the system's own fullscreen at the desktop's mode.

The performance overlay's GPU load on a Mac is the whole graphics card's, marked "GPU (all)"
(macOS keeps no figure for one program), so other apps using it raise it too. Where macOS gives
none, the overlay estimates the game's own, marked "GPU", as before.

Not on macOS: path tracing (MoltenVK has no ray tracing), DLSS, FSR and XeSS and their frame
generation (Windows libraries), and VR. In the game, Cmd+, opens the settings menu as F2 does,
and Ctrl+Cmd+F switches fullscreen. The settings file is kept in
`~/Library/Application Support/sb4-recomp`.

## Building on Linux

x86-64 Linux, on Wayland or X11, with a Vulkan 1.3 driver (Mesa's RADV or ANV, or NVIDIA's
own) and a recent stable Rust. Besides those, the build needs a C toolchain, pkg-config and
libudev's development files (the launcher reads gamepads through it). The game and the launcher
need the Vulkan loader and SDL 3.2 or newer. SDL gives the game its window, sound and gamepads,
and the launcher its sound and the list of screens. Both programs load SDL as they start, so no
ALSA or PipeWire headers are needed: SDL plays through whatever the system uses.

```
sudo apt install build-essential pkg-config libudev-dev libvulkan1 mesa-vulkan-drivers libsdl3-0   # Debian 13, Ubuntu 25.04 and newer
sudo dnf install gcc pkgconf-pkg-config systemd-devel vulkan-loader mesa-vulkan-drivers SDL3       # Fedora 42 and newer
sudo pacman -S --needed base-devel systemd-libs vulkan-icd-loader sdl3                            # Arch, with vulkan-radeon, vulkan-intel or nvidia-utils
```

Ubuntu 24.04 and older have no SDL 3 package. Build SDL 3.2 or newer from
[its source](https://github.com/libsdl-org/SDL/releases) and either install it, or put its
`libSDL3.so.0` beside the game (`game/target/release`), where the game looks first.

```
sh sb4.sh build                                   # builds the tools, then everything, from extracted/
```

`sb4.sh` builds `sb4` and runs it; `cargo build --release -p sb4` and `target/release/sb4 build` do
the same. On Linux, `sb4 build` leaves out the upscaler kits (DLSS, FSR 3, XeSS and their
frame generation are Windows programs) and SDL3.dll. Each program's icon is a PNG file beside it:
`target/release/sb4-launcher.png` and `game/target/release/sb4-game.png`. Last, the build puts
`sb4-launcher.desktop` and `sb4-game.desktop` in `~/.local/share/applications`, so the launcher
is in the desktop's app menu as FaceShip Launcher, and the game's window has its name and icon.
`--no-desktop` leaves them out. The build also says where the game's SDL 3 is, or that none was
found. The programs are `target/release/sb4-launcher` and `game/target/release/sb4-game`.

What is different from Windows:

- **Graphics.** The upscaler and frame generation rows are not shown. Path tracing uses the
  port's own denoiser. Reflex is offered where NVIDIA's driver has `VK_NV_low_latency2`.
- **HDR.** HDR10 works where the desktop offers it to games: KDE Plasma 6 on Wayland, or
  gamescope. Elsewhere the picture is SDR. Linux does not say whether a screen can show HDR, so
  the settings say so. The brightness comes from the settings and the HDR calibration.
- **Windows and screens.** SDL uses Wayland where there is one, else X11
  (`SDL_VIDEO_DRIVER=x11` picks X11). Screens are named as SDL names them.
- **Sound.** The game and the launcher play on the device chosen in the settings, or follow the
  desktop's default device. The console's surround goes to rear speakers where the device has
  them.
- **VR.** OpenXR runtimes are found the Linux way: the file `XR_RUNTIME_JSON` names, else
  `active_runtime.x86_64.json` or `active_runtime.json` in `~/.config/openxr/1/`, then in
  `/etc/xdg/openxr/1/`. For example, Monado or SteamVR. It has not been tried with a headset.

## Playing

Start `target/release/sb4-launcher.exe` (on Linux and macOS `target/release/sb4-launcher`, which
`sb4 build` on Linux also puts in the desktop's app menu as FaceShip Launcher), pick your game
folder or disc image if it does not find it on its own, set your controls, and press Play. The
launcher stays open while you play. The game can also be started on its own: from `game/`, run
`target/release/sb4-game` (`.exe` on Windows). [PLAN.md](PLAN.md) lists its options.

In the game, F2 opens the settings menu (on macOS also Cmd+,): graphics, sound, controls and the
game's own options, and Quit Game. Settings are kept in one file the launcher and the game share
(on Windows in `%APPDATA%\sb4-recomp`).

A texture pack made for the game in the Dolphin emulator's format (a folder of `tex1_...` PNG or
DDS pictures) can be shown too: choose its folder under Graphics in the launcher. Its pictures
come before the HD pack's copies; a texture it has no picture for, or whose file cannot be read,
keeps the HD pack's copy (or the game's own). To make one, turn on Dump textures there (the game then writes
each texture it shows to `texture-dump` beside the settings file), or write them all at once with
`sb4-hd-pack export <game-folder> <out-folder>`; [PLAN.md](PLAN.md), "Texture packs and texture
dumping", says what is read and what is not. Dumped pictures are game data: keep them out of the
repository.

## Updates

A copy made by the setup program is updated by running a newer setup program (its Updates screen
says so). In a git checkout, the launcher looks for a new version as it starts (Settings, Updates). It
follows releases (`vMAJOR.MINOR.PATCH` tags on `main`, whose notes it shows), or every new commit
of `main` if you choose nightly. An update fetches the new source into the checkout and builds it
with `sb4 build` from your own game files, keeping your choices of the optional parts. The
launcher holds no password or token: it goes through the git program, signed in as you are.
See [launcher/README.md](launcher/README.md), "Updates".

## Status

1.0.0 is the first release. On Windows the whole game plays: every mission and world map has
been visited, and each option above was tried in the game ([PLAN.md](PLAN.md) has the
measurements). The Linux port builds and passes its tests, and the game runs headless (no window,
built and run under WSL), but it has not yet been run with a window, a GPU and sound. The macOS
port was built and run on a Mac with a stand-in for the game's code, but the game itself has not
yet run on a Mac. Expect rough edges on both. The Windows setup program was run from a disc's
files to a built launcher; the Linux one was run under WSL up to the build; the macOS one is
built by GitHub Actions and has not yet been run.
Known gaps:

- In the HD pack, the textures whose smaller mip levels are painted to change with distance
  (cloud layers, lava, some grass) still show their originals.
- On Linux, the window, drawing, sound and pads have not yet been seen on a PC with a GPU; the
  HD texture pack builder has not been tried (build with `sb4 build --no-hd`); VR has not been
  tried with a headset; and HDR needs KDE Plasma 6 on Wayland or gamescope.
- On macOS there is no path tracing, upscaler or VR; a Low latency mode stands in for Reflex, and
  HDR goes through EDR. `sb4 build` makes `FaceShip.app`, which has not yet been tried on another
  Mac.

[PLAN.md](PLAN.md) has the design, the measurements and what is open.

## License

FaceShip's own code is free software under the GNU General Public License, version 3 or (at your
option) any later version; see [LICENSE](LICENSE). It covers this project's code only. The game,
its code and its assets belong to their owners and are not part of this repository or its
releases.
