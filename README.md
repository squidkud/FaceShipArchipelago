# FaceShip Archipelago

**Super Mario Galaxy 2 on PC, as an [Archipelago](https://archipelago.gg) multiworld game.**

FaceShip Archipelago is a fork of [FaceShip](https://github.com/tangerineturtle1/Faceship) by
tangerineturtle1, a static recompilation of the Wii game *Super Mario Galaxy 2* (US release, game ID
`SB4E01`) into native PC code. This fork adds:

- an **Archipelago client built into the game** (no program running beside it),
- an **APWorld** (the Archipelago world definition, written from scratch) so you can generate and host
  multiworlds with Super Mario Galaxy 2 in them,
- an **in-game tracker, item pop-ups and a Luma shop**,
- a **Windows setup program** that installs everything, and a **launcher** that updates the game from
  this repository.

It was made with Claude (Anthropic). Everything not about Archipelago (the recompiler, renderer,
launcher, HD textures, VR, and so on) is the upstream project's work; see [Credits](#credits).

> **Status.** Windows is the platform this is made for. Connecting, receiving items, sending checks and
> the star counter were tested in the game; later features (world keys, shuffles, traps, the shop, locked
> transformations, colors) were written against the game's code and checked by generating real multiworlds
> with Archipelago 0.6.9, but not every one has been played through. Expect rough edges and please report
> them (an issue with `archipelago.log` attached is ideal). Linux and macOS builds exist upstream and are
> experimental; the Archipelago parts have not been tried there.

---

## Contents

1. [What you need](#what-you-need)
2. [Installing (Windows)](#installing-windows)
3. [Getting the APWorld and generating a multiworld](#getting-the-apworld-and-generating-a-multiworld)
4. [Connecting the game](#connecting-the-game)
5. [Playing](#playing)
6. [YAML options](#yaml-options)
7. [Updating](#updating)
8. [Everything the setup program and build do](#everything-the-setup-program-and-build-do)
9. [Building by hand, Linux and macOS](#building-by-hand-linux-and-macos)
10. [What FaceShip itself gives you](#what-faceship-itself-gives-you)
11. [Troubleshooting](#troubleshooting)
12. [Repository layout](#repository-layout)
13. [Credits and license](#credits-and-license)

---

## What you need

- **A US copy of Super Mario Galaxy 2** (game ID `SB4E01`). This is the only version supported: the
  recompiled code and every address the mod hooks are for it. PAL, Japanese or Korean copies will not work.
  Your copy comes from a disc you own; nothing of the game is ever downloaded or included here.
- **Best: the game extracted to a folder.** In Dolphin: right-click the game, *Properties*, *Filesystem*
  tab, right-click the disc, *Extract Entire Disc*. A folder is the most reliable input and needs nothing
  else. A disc image works too (see [The common key](#the-common-key)).
- A **Windows 10 or 11, x64** PC with a **Vulkan 1.3** graphics card.
- About **15 minutes** for the first install (more if Rust and Microsoft's C++ build tools are installed
  first, about 5 GB), and about **50 minutes more** on a fast GPU if you choose the optional HD texture pack.
- An Archipelago install (0.6.0 or newer) to generate multiworlds, or a friend who hosts.

This repository and its releases contain **no game code, data or assets and no console keys**. The game's
program is generated on your PC from your own game files, and the launcher's look and sound are read from
those files at run time.

## Installing (Windows)

1. Go to the [Releases page](https://github.com/squidkud/FaceShipArchipelago/releases) and download
   `FaceShip-Setup-<version>-windows-x64.exe` (the newest release). `SHA256SUMS.txt` lists its checksum.
2. Start it. It is not code-signed, so Windows may say "Windows protected your PC": choose *More info*,
   then *Run anyway*.
3. A small window opens with everything on one page:
   - **Your game**: found by itself if it sits beside the setup program or in Downloads, Desktop or
     Documents; otherwise choose it with the button or drop it on the window. **Choose your extracted game
     folder if you can**; a disc image is the second choice.
   - **The Wii common key**, only if your image is encrypted (see below).
   - **Install to**: a `FaceShipArchipelago` folder in your home folder unless you pick another one.
   - **Extras**: the optional HD texture pack and upscaler kits (see [What FaceShip itself gives you](#what-faceship-itself-gives-you)), and the desktop and Start menu shortcuts.
4. Press **Install**. It tells you first what it will install and how much room it needs, then works on its
   own and shows its progress:
   1. installs what building needs where it is missing: **Rust** (from rust-lang.org, checked against its
      checksum), Microsoft's **C++ build tools** (through winget) and **Git** (through winget, for updates);
   2. unpacks FaceShip Archipelago's source, which the setup program carries, into the folder;
   3. makes the folder a git checkout of this repository at the release's tag, so the launcher can update it;
   4. extracts your game into `extracted/` there (not needed if you gave it a folder);
   5. builds the launcher and the game from your game's files;
   6. adds the shortcuts.
5. Press **Play**: it starts the launcher. What the setup printed is kept in `setup-log.txt` in the install folder.

Your game is never downloaded. The internet is needed for Rust, Git, the build tools, the build's libraries
and the optional parts.

### The common key

WIA and RVZ images, and already-extracted folders, need no key. **WBFS, ISO and CISO images are encrypted**
and need the Wii's *common key*: a 16-byte file, or a text file of 32 hex digits. The setup program looks for
a small file with "key" in its name beside the image (or beside itself), checks it against the disc, and
otherwise asks for it. The easy way to avoid all this is to extract the game with Dolphin as described above,
or to convert the image to RVZ in Dolphin (right-click the game, *Convert File*).

### From a terminal

The setup program is the `sb4` tool with the release's source inside, so it takes its commands:
`FaceShip-Setup-<version>-windows-x64.exe setup <disc image or folder> --out <folder>` asks its questions in
the terminal instead. Useful options: `--common-key <file>`, `--no-shortcuts`, `--no-start`, `--yes` (agree
to the installs beforehand). It is a windowed program, so use `start /wait` in cmd or
`Start-Process -Wait -NoNewWindow` in PowerShell to make the terminal wait for it.

## Getting the APWorld and generating a multiworld

The APWorld is `super_mario_galaxy_2.apworld`, attached to each release (the repository's `apworld/` folder
holds its source; `python ap/build_apworld.py` builds it).

1. Put `super_mario_galaxy_2.apworld` in the `custom_worlds` folder of your Archipelago install
   (Archipelago 0.6.0 or newer), or in `worlds/` if you run from source. Whoever generates the multiworld needs it.
2. Each player writes a YAML file (see [YAML options](#yaml-options); *Generate Template Options* in the
   Archipelago launcher writes a complete one). Put the files in `Players/`.
3. Run `ArchipelagoGenerate`, then host the resulting zip on archipelago.gg or with `ArchipelagoServer`.

A minimal YAML:

```yaml
name: Player
game: Super Mario Galaxy 2
Super Mario Galaxy 2:
  goal: bowser
  world_unlock: stars
  power_stars: 120
```

**Play a multiworld on a separate save file.** Stars already taken in a normal save would be sent as checks.
The mod keeps one save per multiworld (`swap_saves`, on by default), so a new multiworld starts empty and the
one you leave is kept.

## Connecting the game

There are two ways; use whichever you prefer.

**From the launcher (easiest).** On the launcher's home screen, open **Archipelago Settings** and fill in
**Server**, **Slot name** and **Password** (leave the password empty if the room has none). Click a field to
type in it and press Enter when done. These are saved in FaceShip's settings file, which the game reads when it
starts. With the server and slot left empty, the game is the plain game. (The password is stored in that file
as you type it.)

**Or with a file.** Create a file called `archipelago.toml` next to FaceShip's `settings.toml`, in
`%APPDATA%\sb4-recomp\`:

```toml
server = "archipelago.gg:38281"
slot = "Player"
password = ""
```

For a server on your own PC, use `server = "ws://localhost:38281"`. The game tries `wss` then `ws` and
reconnects by itself every 5 seconds. Without this file (or with `enabled = false`) the game is the plain
game and nothing from the mod runs.

Other keys of `archipelago.toml` (all optional; booleans are `true` / `false`). The launcher's Archipelago
Settings page also has an **Advanced** box where you can type these lines, one per line, instead of editing the file:

| Key | Default | What it does |
|---|---|---|
| `enabled` | true | `false` turns the whole mod off |
| `skip_intro` | true | a new save goes straight to the ship, without the opening |
| `swap_saves` | true | one save per multiworld |
| `open_luigi_door` | true | the ship's Luigi door is open from the start, and Luigi stays Luigi (the game normally puts Mario back until the story ends) |
| `zoom_out` | true | the world map's Zoom Out button is there from world 1 |
| `barrier_count` | true | the world map's star barriers read the multiworld's stars (Power and Green together) instead of the save's count; needed for barriers over 120 with `goal: green_stars`. Turn it off if a save stops loading |
| `fast_demos` | false | holding **+** during a cutscene runs it about eight times faster |
| `real_freeze` | true | the Freeze Trap freezes Mario in every galaxy; set `false` if a galaxy crashes on load |
| `shop_luma` | true | the Luma shop's Luma stands on the ship deck |
| `shop_luma_color` | 3 | the shop Luma's color (1 blue, 2 green, 3 red, 5 pink, …) |
| `mario_color`, `luigi_color` | slot data | outfit colors for testing without a multiworld |
| `world_keys` | none | test: `"1,3"` opens worlds by those keys (7 is the special world) |
| `locked_forms` | none | test: `"Yoshi, Fire Flower"` (or `all`) locks those transformations |
| `count_stars`, `apply_stars`, `count_skip` | on | switches to find which part of the mod causes a crash |

Files the mod writes beside `settings.toml`:

| File | What it is |
|---|---|
| `archipelago.log` | everything that happens (recreated at each start); attach it to bug reports |
| `archipelago-state.json` | what was already applied to your save, per seed and slot |

## Playing

1. Start the launcher, set your controls if you like, and press **Play**.
2. **Choose an empty save file.**
3. Check `archipelago.log`: you should see the connection, your slot, then received items.
4. Take a star: the line `star taken` appears and the item is sent.

**What happens in a multiworld**

- **Every star is a check**: "Honeyhop Galaxy - Star 2", and so on, across the 49 galaxies (one star is one
  scenario of a galaxy, including Green Stars and comet stars). Taking one sends an item to someone in the multiworld.
- **Items** you receive include Power Stars, Green Stars, 1-Ups, Star Bits, world keys, transformation items
  and traps. The game's star counter, and so the stars that worlds and gates ask for, counts what you have
  **received**, not what you took.
- **Stars taken by others** (release, collect) are written into your save as soon as Mario is in a level.
- **Pop-ups** at the bottom right show items sent and received (up to four at a time); a "Saving…" note shows
  at the bottom left when the game autosaves. F2 (the settings menu) hides the pop-ups.
- **Tracker.** When connected, the pause menu has a **Tracker** tab: your counters, the items that unlock
  something, and for each world its galaxies with one dot per star (green done, yellow doable now, grey not yet;
  a square is a Green Star). A world that is still closed shows `???` and what opens it.
- **Luma shop.** A Luma on the ship's deck sells items from anyone's world for Star Bits. Each shelf is a
  location ("Luma Shop - Item N"). Talk to it (A), then choose with up/down and buy with Enter or a click; Esc closes.
- **Goals.** `bowser`: take the Grand Star of Bowser's Galaxy Generator (the normal game). `all_stars`: every
  star and Comet Medal, ending with the second star of the Grandmaster Galaxy. `green_stars`: the Green Stars.
  The goal is sent to the server as soon as it is reached.
- **Worlds open** either with Power Stars (the game's own thresholds, your own, or random ones) or with
  **world keys**. With keys, all worlds show on the Grand Map (Zoom Out button) and you travel between them
  there; a world without its key shows a padlock and refuses you with a sound.
- **Locked transformations.** Each form you choose becomes an item. Until it arrives, its power-up cannot be
  picked up, Yoshi cannot be ridden, and Yoshi's fruits cannot be eaten.
- **Shuffles.** Galaxies, music and skies can be shuffled. Choosing a galaxy on the map starts the galaxy that
  sits in its place; its dome, name plate and panel show it.
- **Hungry Lumas** of the world maps can ask a different number of Star Bits.
- **Added controls** (Controls menu): *Camera stick as D-pad* makes the right stick act as the four D-pad
  directions; *Reset the pointer* binds a key to recenter the pointer (keyboard and pad).

## YAML options

Every option of the APWorld. Defaults are in brackets.

| Option | Values | What it does |
|---|---|---|
| `goal` | `bowser` [default], `all_stars` (alias `grandmaster`), `green_stars` | what ends the game, see above |
| `green_goal` | `last_green_star` [default], `grandmaster_comet` | with `green_stars`, how it ends |
| `bowser_stars` | 0–120 [70], `random` works | Power Stars asked by the last barrier before Bowser's Galaxy Generator |
| `power_stars` | 60–120 [120] | Power Stars among the items |
| `green_stars_mode` | `custom` [default], `random_low` (1–40), `random_medium` (1–120), `random_high` (80–120) | how many Green Stars the game has: your number, or the seed's pick |
| `green_stars` | 0–120 [0] | with `custom`, how many Green Stars the game has (0: none with the Bowser goal, all 120 with `goal: green_stars`). The seed picks which ones; the others are not places of the multiworld and are not shown in the game (not on the star select, not in the tracker). `all_stars` always has all 120 |
| `world_unlock` | `stars` [default], `keys` | how worlds open |
| `starting_world` | `world_1` … `world_6`, `world_s`, `random_world` | with keys, the world open from the start |
| `star_requirements` | `vanilla` [default], `custom`, `shuffled` | with stars, how many each world asks |
| `world_star_requirements` | 7 numbers [0, 5, 15, 30, 45, 65, 90] | read with `custom` (worlds 1–7, the last is the special world) |
| `shuffle_galaxies` | `off` [default], `inside_world`, `all_worlds` | galaxies trade places (Bowser's Galaxy Generator and the Grandmaster Galaxy stay put unless the goal says otherwise) |
| `shuffle_music` | on/off | the 45 musical pieces trade places |
| `shuffle_skyboxes` | on/off | the skies trade places |
| `hungry_lumas` | `vanilla` [default], `custom`, `random_low`, `random_medium`, `random_high` | Star Bits the 7 world-map Hungry Lumas ask (300, 700, 1000, 1200, 1500, 1800, 2000 in the game) |
| `hungry_luma_requirements` | 7 numbers | read with `custom` |
| `unlock_transformations` | list, or `all` | forms that need their item: Bee Mushroom, Boo Mushroom, Spring Mushroom, Fire Flower, Rock Mushroom, Cloud Flower, Rainbow Star, Yoshi, Dash Pepper, Blimp Fruit, Bulb Berry, Spin Drill |
| `difficulty` | beginner / intermediate / advanced / expert [beginner] | what the stars and the Comet Medals need when a form is locked: the higher the level, the harder the game (fewer forms asked, more tricks; at the top levels some stars can only be done as Luigi, and the tracker says so). The full list is in [this sheet](https://docs.google.com/spreadsheets/d/197KNKaFVw_Te--0refuHChMA2M7nwp0pLu4POuemygc/edit?usp=sharing) |
| `trap_percentage` | 0–100 [0] | share of filler items that become traps |
| `trap_types` | list [all] | Fire, Shock, Freeze, Spike, Star Bit Thief, Quake, Confusion |
| `comet_medals` | true / false [true] | true: the 49 Comet Medals are items and places of the multiworld, with the Archipelago logo on the medal and its picture. false: the medals stay the game's own, with the game's own medal and picture (the client says when one is taken, and the comet stars of that galaxy open at once). With `green_stars` they only count if the medal can be taken in a star of the pool; the Grandmaster comet goal keeps them in anyway |
| `shop_items` | 1–20 [8] | shelves in the Luma shop |
| `shop_min_price`, `shop_max_price` | [100], [2000] | Star Bit prices, rising evenly from min to max |
| `mario_color`, `luigi_color` | `default`, `red`, `green`, `blue`, `yellow`, `purple`, `orange`, `pink`, `black`, `white`, `random_color` | outfit color (shirt and cap; overalls and skin are unchanged; transformation suits are not recolored) |

A full YAML:

```yaml
name: Player
game: Super Mario Galaxy 2
Super Mario Galaxy 2:
  goal: bowser
  bowser_stars: 70
  power_stars: 120
  green_stars_mode: custom   # or random_low, random_medium, random_high
  green_stars: 0
  world_unlock: keys
  starting_world: random_world
  shuffle_galaxies: inside_world
  shuffle_music: true
  hungry_lumas: random_medium
  unlock_transformations: [Yoshi, Fire Flower]
  trap_percentage: 10
  shop_items: 8
  mario_color: random_color
  luigi_color: green
```

**Traps**: Fire (Mario burns), Shock (electric shock), Freeze (Mario is frozen), Spike (a hit that hurts), Star
Bit Thief (takes up to 50 Star Bits), Quake (the camera shakes for 10 s), Confusion (the stick is inverted for
20 s). The first four cost one health point. A trap that cannot start (Mario is hurt, in a cutscene, in the air
for spikes) waits until it can.

**Logic notes.** Star gates on the world maps (14 of them) are in the logic: a galaxy needs the biggest
requirement of the gates on every path to it. Forms that a star needs (Green Stars included) are required
before that star counts as reachable. The Hungry Lumas are not in the logic (Star Bits come from everywhere).

## Updating

The setup program makes the install folder a **git checkout of this repository**, so the launcher updates it:

- Open the launcher's **Settings, Updates**. It checks as it starts. By default it follows **releases** (tags
  `vMAJOR.MINOR.PATCH`, whose notes it shows); you can choose **nightly** to follow every commit of `main`.
- An update fetches the new source and rebuilds with `sb4 build` from your own game files, keeping your
  choices of the optional parts. The launcher holds no password or token: it goes through the git program.
- The launcher refuses to update if you changed tracked files, are not on `main`, or are ahead of the
  repository. If Git is missing, install it from [git-scm.com](https://git-scm.com) and run the setup program again.
- A copy made by an older setup program (no `.git` folder) cannot update itself: run a newer setup program on the same folder.

To add or leave out an optional part, run the setup program again and change it.

## Everything the setup program and build do

If you are building by hand, or want to know what the setup program runs:

```
cargo build --release -p sb4            # the tools
target/release/sb4 build                # everything, from extracted/
```

`sb4 build` recompiles the game's code into `game/code`, builds the launcher
(`target/release/sb4-launcher.exe`) and the game (`game/target/release/sb4-game.exe`) with icons taken from
your game's files, and fetches the optional parts you chose. Each step skips what is up to date. `--dry-run`
says what would be built; `--sequential` builds one program at a time. `sb4 extract <disc image> --out extracted`
extracts a disc (with `--common-key <file>` for encrypted images).

The recompiler reads the extracted folder and generates the game's code into `game/code`. That folder, the
extracted files, saves (`game/nand`), the HD pack and build output are git-ignored and stay on your machine.

**Optional parts** (`--hd` / `--no-hd`, `--dlss`, `--fsr`, `--xess`, or `--no-…`): asked once on a terminal;
the choice is kept in `hd/choices.txt`. Turning a part off never removes what is already built.

**By hand**, the same steps are:

```
target/release/sb4 recompile extracted            # generates game/code from your files
target/release/sb4 hd-pack                        # the HD texture pack: hd/pack (optional)
target/release/sb4 kits fsr xess dlss             # the upscaler kits: hd/kits (optional)
cargo build --release -p sb4-launcher             # the launcher
target/release/sb4-launcher --write-game-icon extracted game/app/icon.ico
target/release/sb4-launcher --write-icon extracted launcher/icon.ico
cargo build --release -p sb4-launcher             # the launcher again, now with its icon
cd game && cargo build --release                  # the game
target/release/sb4 sdl                            # SDL3.dll beside the game
```

If the checkout is deep, the Windows linker can fail with `LNK1104` (paths over 260 characters); `sb4 build`
then uses a short folder for cargo's intermediate files and says when the folder is too deep to build in.

**Making a release (maintainers).** In the repository's *Actions* tab: run **release** with a version (it
builds the APWorld, creates the annotated tag from `.github/release-notes.md` and the GitHub release), then
run **Windows setup program** with that tag (it builds the installer and attaches it with `SHA256SUMS.txt`).

## Building by hand, Linux and macOS

These are upstream's ports. They build, but the game has not been run with a window and a GPU on Linux, or on
a Mac, and the Archipelago additions have not been tried there.

**Linux (x86-64, Wayland or X11).** A Vulkan 1.3 driver, a C toolchain, pkg-config, libudev's development
files and SDL 3.2 or newer (Ubuntu 24.04 and older have no package: build it from
[source](https://github.com/libsdl-org/SDL/releases) or put its `libSDL3.so.0` beside the game).

```
sudo apt install build-essential pkg-config libudev-dev libvulkan1 mesa-vulkan-drivers libsdl3-0   # Debian 13, Ubuntu 25.04+
sudo dnf install gcc pkgconf-pkg-config systemd-devel vulkan-loader mesa-vulkan-drivers SDL3       # Fedora 42+
sudo pacman -S --needed base-devel systemd-libs vulkan-icd-loader sdl3                             # Arch (+ vulkan-radeon / vulkan-intel / nvidia-utils)
sh sb4.sh build
```

Differences from Windows: no DLSS/FSR/XeSS kits; path tracing uses the port's own denoiser; Reflex where
NVIDIA's driver offers it; HDR on KDE Plasma 6 (Wayland) or gamescope; OpenXR runtimes found through
`XR_RUNTIME_JSON` or `~/.config/openxr/1/`. `sb4 build` also installs `.desktop` entries (`--no-desktop` skips them).

**macOS (Apple Silicon).** Needs Rust and [Homebrew](https://brew.sh) (`brew install vulkan-loader molten-vk sdl3`).
`sb4 build` ends by making `target/release/FaceShip.app`, with the Vulkan loader, MoltenVK and SDL copied into
it (signed ad hoc, not notarized: right-click, Open on another Mac). No path tracing, upscalers or VR; HDR goes
through EDR and a Low latency mode stands in for Reflex.

## What FaceShip itself gives you

FaceShip is a static recompilation: every PowerPC function in the game's executable is translated ahead of time
into Rust and runs natively against a Rust reimplementation of the console. No emulator core, interpreter or JIT.

- **The whole game**: all 250 missions and the eight world maps, with music and sound, three languages
  (English, French, Spanish) and saves.
- **Any screen**: any aspect ratio (16:9, 21:9, 32:9 or custom) with the 3D view widened, not stretched;
  windowed, borderless or exclusive fullscreen.
- **Any frame rate**: the game keeps its 60 ticks a second and frames are drawn between them, uncapped or capped.
- **Graphics**: Vulkan, MSAA, internal resolution from 480p to 4320p, native HDR (HDR10 and scRGB), NVIDIA DLSS
  (Ray Reconstruction, frame generation), AMD FSR 3 (frame generation), Intel XeSS, NVIDIA Reflex.
- **Path tracing**: light, shadows, bounce light and reflections on any GPU with Vulkan ray tracing.
- **HD textures**: an optional pack of the game's own textures upscaled 4x per side, made on your PC from your
  files (about 1.2 GB, about 50 minutes on a fast GPU). Dolphin-format texture packs also work, and the game can
  dump its textures to make one (keep dumps out of the repository).
- **Controls**: keyboard and mouse, XInput pads, PlayStation and Switch pads through SDL 3 (pointing by turning
  the pad or by its touchpad, shake to spin, vibration). Everything is rebindable. A second player can join
  (Co-Star Mode).
- **In the game**: F2 opens a settings menu (graphics, sound, controls, mod options), a real pause, fast-forward,
  text speed, saves with backups, kept crash reports.
- **VR**: a theater mode through OpenXR.
- **The launcher**: dressed in the game's own graphics and sounds (read from your files at run time), with every
  setting, the controls, the game files, saves and updates.

**Upscaler kits** are each their maker's own program, fetched into `hd/kits` (never into the repository) and
checked against a pinned hash: AMD FSR (73 MB), Intel XeSS (77 MB), NVIDIA DLSS (276 MB, GeForce RTX only; NVIDIA's
licences are kept with it, and while DLSS is on, NVIDIA's driver updater contacts NVIDIA at each start).
`sb4 kits --list` lists them. **Gamepads** use `SDL3.dll` 3.4.22, downloaded once and checked against a pinned SHA-256.

Left out on purpose: the Wii Remote wrist-strap warning at boot and the HOME menu.

[PLAN.md](PLAN.md) has upstream's design notes, measurements and the game's own command-line options.
[docs/ARCHIPELAGO.md](docs/ARCHIPELAGO.md) is the detailed (French) developer log of the Archipelago mod:
which game functions are hooked and why.

## Troubleshooting

- **Nothing happens / the game is vanilla**: check `archipelago.toml` exists in `%APPDATA%\sb4-recomp\` with a
  `server` and a `slot`, and that `enabled` is not `false`.
- **Cannot connect**: read `archipelago.log`. Check the address, port, slot name (exact) and password. For a
  local server use `ws://localhost:38281`.
- **Setup says it needs a key**: your image is encrypted. Extract the game with Dolphin instead, or provide the
  common key file ([The common key](#the-common-key)).
- **The setup cannot find the game**: make sure it is the US copy (SB4E01).
- **A galaxy crashes on load**: try `real_freeze = false`, then `count_stars = false` / `apply_stars = false`
  to narrow it down, and send `archipelago.log` and the crash report.
- **The launcher cannot update**: Git is missing, tracked files were modified, or the copy has no `.git` folder
  ([Updating](#updating)).
- **Wrong version of the game / strange behavior in an old save**: use a new empty save for each multiworld.

## Repository layout

| Path | What it holds |
|---|---|
| `apworld/` | the Archipelago world (Python), including the game's data and logic |
| `ap/` | scripts that build the APWorld and its data |
| `crates/archipelago/` | the Archipelago client and tracker logic (Rust) |
| `game/` | the game: the recompiled code's host, `sb4.cfg` (functions and hooks) and `app/src/archipelago.rs` (the mod's hooks) |
| `crates/look/`, `crates/render/` | the in-game menus, tracker, pop-ups and shop; the renderer |
| `launcher/`, `tools/sb4/` | the launcher; the `sb4` tools and the setup program |
| `.github/` | the release and Windows-setup workflows |
| `docs/` | the Archipelago developer notes |

## Credits and license

- **FaceShip**, the recompilation, renderer, launcher, HD pipeline and tools: [tangerineturtle1](https://github.com/tangerineturtle1/Faceship).
- **FaceShip Archipelago**, the multiworld mod, APWorld, tracker, shop, setup and update changes: made with Claude (Anthropic).
- HD upscaling models: [4x-PBRify_UpscalerV4](https://github.com/Kim2091/Kim2091-Models) by Kim2091 (CC0) and
  [HDcube](https://github.com/Venomalia/HDcube) by Venomalia. [SDL](https://github.com/libsdl-org/SDL) is under the zlib licence.
- [Archipelago](https://archipelago.gg) is a project of its community.

FaceShip's own code is free software under the **GNU General Public License, version 3 or (at your option) any
later version**; see [LICENSE](LICENSE). It covers this project's code only. *Super Mario Galaxy 2*, its code and
its assets belong to Nintendo and are not part of this repository or its releases. This project is unofficial and
not affiliated with or endorsed by Nintendo.
