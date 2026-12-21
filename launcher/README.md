# FaceShip Archipelago Launcher

The launcher for **Starship**, the PC recompilation of SB4E01. It picks the game files, edits
every setting the runtime reads, rebinds controls, plays the game's music, and starts the game.
It writes `%APPDATA%\sb4-recomp\settings.toml`, on macOS
`~/Library/Application Support/sb4-recomp/settings.toml` (the schema is the `sb4-settings` crate
in `crates/settings`).

On macOS it is usually started as `Starship.app`, which `sb4 build` makes with the game beside
it. Run from the app, the game's saves are in `~/Library/Application Support/sb4-recomp/nand`
(not in the app), and the Game Files screen uses that folder. An app inside the checkout finds
the checkout, and an update makes the app again (an update whose app cannot be made fails, and
the old version is put back). An app moved elsewhere uses the game folder the settings name,
extracts a disc into `~/Library/Application Support/sb4-recomp/game-files`, and says that updates
need a checkout.

## Screens and navigation

The window has no Windows title bar: the game's picture of the player's ship, the launcher's
name and minimize / maximize / close buttons (the game's own marks) sit straight over the sky
at the top, with no band or line dividing them
from the rest. Drag along the top to move the window; double-click there to maximize; drag any
edge or corner to resize. On Windows 11 the window has rounded corners and a thin edge in
the blue of the sky. On macOS the window keeps the system's own close, minimize and zoom
buttons at the top left, over the sky, in place of the game's marks, and resizes as any Mac
window does.

Below it, the game's logo sits top left. A large menu in white lettering runs down the left:
the game's white select button, with its cyan glow round it, sits under the item the pointer
is on, or was last on: it stays there when the pointer leaves the menu, and the keys go on from
it. A screen that opens has it on the item chosen there last. On Settings
the open page's name stays gold while the button is on another item, and pointing at an item
does not turn the page: the keys or a click do. Game Files, Settings and Music open in a panel
to the right. Key hints along the bottom are the game's own button pictures. Home has no
panel: a small glass plate at the bottom right says whether the game can start and what is
playing.

Everything reacts to the pointer at once, with no easing. A short tick plays when the pointer
reaches another menu item or list line; other controls light up silently. Each sound waits a
moment before it can play again, and the tick keeps quiet right after a louder sound, so quick
movements never pile sounds up.

| Screen | Menu | Panel |
|---|---|---|
| Home | Play, Game Files, Settings, Music, Check for Updates, Quit | None: a glass plate at the bottom right with Installed or what is missing, and the music playing |
| Game Files | Game Folder, Disc Image, Common Key, Reload Look, Import Save, Save Options, Back | The three paths with Browse and Clear, what was read from the game, and "Save data": where the save is, when it was last written, its three files and its backups (on the two save items it comes first) |
| Settings | Display, Graphics, Audio, Controls, VR, Back | That page's settings, ending in "Reset This Page". Graphics has "FPS counter": Off, On (a frame-rate counter in the game's own lettering) or Dev (a panel with frame times, 1% lows, a graph, CPU, GPU and memory use); F3 in the game switches |
| Music | Shuffle, Music on/off, Back | The soundtrack in album order, each title the game has a recording of |
| Updates | Check Now, Update Now, Check at Start, Install by Itself, Follow, HD Texture Pack, NVIDIA DLSS, Back | The version installed, the state of updating, the three settings, and what an update builds |

Keyboard and gamepad work everywhere: Up/Down (or the D-pad) move, Enter / Space
/ A (Cross) selects, Escape / Backspace / B (Circle) goes back. The hints at the foot show
the buttons of the device touched last (A and B, Cross and Circle, or Enter and Esc), or the
ones the Controls page's "Show buttons of" names; "Wii" shows the game's own A and B. On
Settings, Select steps into the page;
in a page, Left/Right change the focused row, Select flips switches and opens lists. On Home,
Back moves to Quit, and Back again quits.

Settings save themselves 0.6 s after the last change, and as the launcher closes; "Saved" and the game's check mark fade
in at the right of the page's title band.

The renderer is wgpu with **Vulkan only** (no Direct3D, OpenGL or fallback), as is the game.
On macOS, where wgpu has no Vulkan, it is Metal.
If no Vulkan driver is present the launcher says so, in a message box of the system's when it was
not started from a terminal, and exits.

## The same settings inside the game

F2 in the game (or both sticks held a moment) opens this same Settings screen over the game:
the menu of pages, the open page in its window and the key hints are drawn by the same code
(`crates/look/src/settings.rs`), from the same game files, so it looks and works as it does
here. A normal game has Display, Graphics, Audio and Controls; the VR page is there only while
the game is played in a headset. In place of Back its menu begins with Resume, which closes it,
and ends in Quit Game, which asks first and then ends the game, back to the launcher.

It sounds the same too: the tick, select and back sounds are these same sounds of the game,
at the same levels, played over the game's own sound at the effects volume. Only the Audio
page's "Test effects" row with its "Play a Sound" button is left out there, where the game's
own sound is the test.

What the running game can change takes effect at once: the frame-rate cap, vsync, frame
interpolation, the FPS counter, internal resolution, anisotropic and texture filtering, HUD
placement, the master, music and effects volume, the output device, and every control setting
and binding. Window mode, monitor, resolution, refresh rate, aspect ratio, anti-aliasing and HD
textures apply the next time the game starts, and say so under the option in the game.
"Launcher music" is the launcher's own and is only saved there.

In the game the music volume acts on what the game itself plays as music (its sequenced and
streamed tracks and its jingles, and the title screen's tune) and the effects volume on every
other sound, voices, ambience and the Wii Remote's own sounds included; each is multiplied by the master volume, as here.

The game writes each change to the settings file at once, only the values changed. The
launcher looks at the file once a second and takes in every page the game changed (unless
that page has an unsaved change of its own here), so its next save does not put the old
values back.

## Everything on screen and everything you hear comes from the game

The launcher has **no artwork, fonts, shapes, sound effects or music of its own**, and no
stand-ins for them. All of it is read from the player's extracted game folder each time the
launcher starts, decoded in memory, and never copied or cached.

| What you see or hear | Where it comes from in the game files |
|---|---|
| All text | The game's message font (`LocalizeData/<language>/LayoutData/Font.arc`), mostly in one colour; the key hints along the bottom in a white gradient and the open Settings page's name in a gold one, each with an outline |
| Arrows and music notes | The message font's own characters |
| Key hints | The game's button picture font (`PictureFont.brfnt` in the same archive). For an Xbox pad, a PlayStation pad, the keyboard or VR hand controllers they are built in code on that font's own buttons, lettered with the message font (`crates/look/src/prompts.rs`): the one thing drawn rather than read, by decision, and still not stored anywhere |
| Title logo | The title layout (`LayoutData/TitleLogo.arc`): each picture placed where the layout file puts it |
| Ship beside "FaceShip Archipelago Launcher", window and taskbar icon | The game's picture of the player's ship from its credits (`ObjectData/StaffRollDecorateFaceShip.arc`); without it the icon is the squarest solid picture of the title logo, and the title strip shows the name alone |
| Main backdrop | The world map skies of Worlds 1 to 6 and World S (`LayoutData/ResultMapBG.arc`), enlarged smoothly with a slow pan of its own (it does not follow the pointer); every 10 s another one, picked at random, fades in |
| Star field and glow over the skies | The title-screen sky model (`ObjectData/BeyondTitleSky.arc`) |
| Panels, dialogs, open drop-down lists, the stick rings | The system window (`LayoutData/SysInfoWindow.arc`, `MySysInfoWindow.tpl`): its white ring round a teal inside, over the same shape as a shadow. A panel has a white sheet across the middle, as the game's "Select an icon" window does; a dialog is the window all teal; an open drop-down list is a white sheet in a teal ring |
| Boxes that hold text (paths, lists, steppers, bindings, choices), list highlights, slider tracks, the scroll handle | The galaxy name plate (`LayoutData/GalaxyNamePlate.arc`, `MyFileNamePlate.tpl`), with its outline piece as the shadow and, on a lit box, as a teal edge |
| Buttons (Browse, Play a Sound and the like), the big menu's chosen item | The select button piece the game's pause menu and system windows use: white with a blue rim over a shadow, with the game's cyan shine while pointed at; the main action's fades to a deeper blue. Under the big menu's chosen item it sits in a glow of the same cyan |
| Short messages over the window | The talk balloon (`LayoutData/TalkBalloonStretch.arc`), white with dark text |
| Rules under headings, between choices, scroll tracks | The dotted line from the galaxy information window (`MyDotLine.tpl`) repeated |
| Scroll arrows | The Star Bit bank's up/down arrow (`LayoutData/StarPieceBank.arc`) |
| The mark on a list's chosen line, stepper arrows | The Mii-select arrow |
| Ticks and crosses | The game's own check and cross marks |
| Slider knobs, track markers | The power star |
| Minimize / maximize / close | The game's minus, square and cross marks |
| Flat fills, dimming | The solid filler texture the game stretches for its own fades |
| Pointer | The game's pointing hand, open or gripping, each with its own shadow |
| Tick / select / back / play sounds | The game's own menu sound effects, played from its sound bank, the tick at a sixth of full volume and select and back at a third |
| Music | Any of the game's streams (see below), with its own loop point |

The only things the launcher supplies are the words, the layout, and the colours the game's
pieces are tinted with. A complete game folder has every piece named here. If one is missing,
the launcher makes do with what it has: another of the game's pieces or fonts, plain letters
in the game's font, a flat colour, the system's own pointer or icon, or nothing.

Because of this the launcher cannot draw anything without the game. If it has no usable game
folder when it starts, it asks for one with the operating system's own message and folder
dialogs, and opens its window only once the game's font and button piece have been read.

Screenshots show game art, so none are kept in the repository.

## Music

The Music screen lists the soundtrack album's titles in the album's order, each paired with
the game's recording of it (`AudioRes/Stream/*.ast`); the pairings follow the game's own stage
table and the recordings' lengths. Titles are words the launcher supplies, like its other
text; what plays is always the game's recording. Titles the game has no recording for (music
it plays from notes, such as jingles and some bosses) are left out, so the list is numbered
without gaps. The chosen track is remembered (`launcher.music_track`); Shuffle
(`music_shuffle`) picks another when one ends.

## Updates

The Updates screen keeps the launcher and the game up to date from the project's GitHub page.
The page is private, so GitHub's web interface answers "not found" to anyone who is not signed
in, and the launcher never talks to GitHub itself: it asks the **git program**, which on the
player's PC is signed in through its own credential manager (Git Credential Manager), and what
git can reach the launcher can reach. The launcher holds no password or token and never opens a
sign-in of its own; git is told never to ask (`GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`),
so a PC where git is not signed in gets a plain message instead of a prompt. Nothing about the
player is sent: only "which versions exist".

An update cannot be a download, because the game's program holds code translated from the
player's own disc. So an update gets the new **source** into the checkout the launcher runs from
and **builds it on this PC** with the project's own command, from the player's own game files.
A launcher that is not inside a checkout of the project (no `game/`, `tools/sb4` and `.git`
above its program) says so and does not offer updating: a folder the setup program made is
updated by running a newer setup program (`tools/sb4/src/setup.rs`).

Releases are annotated git tags `vMAJOR.MINOR.PATCH` on `main`, the tag's message being the
release's notes (shown in the window as rows). The newest is the highest number, not the last
tag (`v1.10.0` is above `v1.9.0`). With no tag at all the screen says that no release has been
published yet; that is not an error.

| Setting (`[updates]`) | Default | Meaning |
|---|---|---|
| `check_at_start` | on | Look for a new version when the launcher starts |
| `install_by_itself` | on | Install what is found without being asked, and start the launcher again afterwards when nothing is going on |
| `follow` | `releases` | `releases`, or `nightly` for the newest commit of `main` (files that say `every_change`, its first name, mean the same) |

**Checking** (on a thread; `git ls-remote`, then a fetch of the new release's history and notes
that changes no file) never blocks the window. Failures are told in plain words: no network,
git not signed in to GitHub, git not installed, GitHub too slow (45 s), this copy not in a
checkout.

**Installing** goes step by step on a thread, stopping safely at the first failure:

1. It **refuses**, changing nothing, when tracked files were changed by hand, when HEAD is on a
   branch other than `main` (a detached HEAD is accepted only exactly at a release), or when
   there are commits that GitHub does not have. Nothing is
   discarded, forced, reset hard or cleaned.
2. It moves forward only (`merge --ff-only`) to the release, or to `origin/main`.
3. It builds: `cargo build --release --locked -p sb4`, then `sb4 build <the extracted game
   folder of the settings>`, told what the player chose on the Updates screen (HD Texture Pack,
   NVIDIA DLSS: kept in `hd/choices.txt` of the checkout, where `sb4 build` reads it too; what is
   not chosen is an HD pack only where one is made or begun, NVIDIA's kit only where it is
   fetched or there is an NVIDIA card, and the AMD and Intel kits), at a lower priority so
   that the PC stays usable, every line of output going to `update.log` beside the settings
   file. The window shows the step (`==> [n/N]` headings of `sb4 build`), the latest line
   (`[hd-pack]` progress, Cargo's `Compiling`), a bar and the time taken. Cargo is found on the
   `PATH` or in `%USERPROFILE%\.cargo\bin`.
4. A running program's file can be renamed but not written over on Windows, so before cargo
   links, the running launcher's program (and the copy Cargo keeps in `deps`), the game's and
   `sb4`'s, when they run, are renamed aside (`.old`), each leaving a copy of itself in its place
   (so a build that is broken off never leaves the launcher without a program), and put back if
   the build fails; leftovers are deleted at the next start. A game started while the update
   builds is moved aside the same way. The game that runs keeps running, and Play keeps starting the
   old game program until the new one replaces it.
5. If the build fails, `git reset --keep` returns to the commit from before (it refuses rather
   than lose a change), the old programs come back, and the window says that the old version is
   still there and works, with where the log is.
6. When done, "Restart the Launcher" starts the new program with the same arguments and ends
   the old one. With "Install by Itself" on, that happens by itself after "Restarting in 5 s"
   (with a way to stop it), only if the game is not running and nothing is open (a list, a
   prompt, a message, a file dialog, a held mouse button). Without the extracted game folder in
   the settings nothing is installed by itself: the window says to choose it first.

Only one update runs at a time, also across two launchers: `update.lock` beside the settings is
made with "create new" and kept fresh by a thread of the running update (a lock not refreshed for 45 s, or
of a process that is gone, is a dead launcher's and is taken over). Closing the launcher during an update asks first (Keep
Updating by default; left and right choose Close Anyway on keys and gamepad), and closing for
real removes the lock; the build
is ended with it (a Windows job object; on macOS, the build's process groups), and `update-state.toml` records what it was going from
and to, so that the next start shows "Continue Update" and "Go Back" (`git reset --keep` and the
old programs back).

On Home the glass plate shows one line while an update is there, being installed or ready.

`sb4-launcher --check-updates` and `sb4-launcher --install-update` do the same without a window,
printing each step (`--settings <file>` names the settings). `--page updates --updates-state
<name>` shows the screen in a state that is hard to reach, for screenshots.

## Saves

The game keeps its save in the console's internal storage as the port has it: `game/nand` in a
checkout, else `nand` beside the game program, file
`title/00010000/53423445/data/GameData.bin` (12,448 bytes, as on a Wii or in Dolphin) with
`banner.bin` beside it, which the game will not take a save without (a save put there by hand
without one gets a plain one when the game starts, and the real one at its next save). The Game Files screen shows
that save in its "Save data" part: where it is, when it was last written, and for each of the
three files "empty" or the stars and the date of its last save, as the game's own file select
shows them. All of it is in `src/saves.rs`, which says how the file is laid out and checked.

- **Import Save** lists Dolphin's save (found in the folder Dolphin's registry entry or its
  `Config/Dolphin.ini` (`NANDRootPath`) name, in the system's Documents folder wherever it has been
  moved to (OneDrive does), in `%APPDATA%\Dolphin Emulator` or in the usual folders on Linux and macOS,
  with its date and stars) and offers a file or a folder to choose. A file is checked before
  anything is replaced: size, header, check number and the layout of its blocks, and from the
  folder it was found in, which region's game it is from. What may be chosen: the `GameData.bin`
  of Dolphin's storage or of a Wii's, a copy of it under any name, or a folder with it somewhere
  below: Dolphin's user folder, its `Wii` folder, a portable Dolphin's own folder (with `User`
  inside), the folder of the title, `data`. Another thing is said to be what it is and left alone
  (a `banner.bin`, a `SYSCONF`, a zip, a save that is cut short, empty, damaged or another game's),
  and a file that another program has open (Dolphin does while it plays) says so. A Wii's own
  `data.bin` (from `private/wii/title/SB4E` on its SD card, or exported by Dolphin) is locked with
  the console's keys, which the project does not carry: it is recognised (by the `Bk` header after
  its first 0xF0C0 bytes), also in the card's folders, and opened with a key file of yours (Save
  Options, Save Key File: 32 bytes, or 64 hex digits, the key and then its starting value; the
  launcher tries the file again once you choose one). Without one the message says to import it
  into Dolphin first (Tools, Import Wii Save) and choose the `GameData.bin` Dolphin keeps. A save is
  also looked for in the folders below the one you pick, nearest first. A save that passes is
  shown beside the one now in place and "Replace your save?" is asked, starting on "Keep mine"; a
  European, Japanese or Korean save (from the folder it is in, 53423450, 5342344A, 5342344B)
  says it may not work: its file is read the same way, but it has not been tried in this game. The save that was there is always copied to a
  dated backup first, a file marked read-only included. If there was no save, the folders the
  game expects are made, with the `banner.bin` found beside the imported save, or made from the
  game's own files (its title lines from the system messages, the banner picture and the icon of
  the save).
- **Save Options** has Back Up Save (a copy by hand in `saves` beside the settings file),
  Restore a Backup (newest first, with date, kind and stars; the present save is backed up
  first), Export Save (a copy where you choose; named `GameData.bin` it takes the picture file along, so
  that the two can be put in a Dolphin's storage together), Open Save Folder and Delete Save (asks, says
  what is lost, and keeps a backup all the same). The launcher keeps its own backups, made
  before it changes the save, to the last 10; backups made by hand are never removed. The game
  adds its own to the same folder ("before playing": the save as it was before a play
  session's first save, the last 10), and they are listed and restored with the rest.
- Nothing is changed while the game runs, whether the launcher started it or not: it says why
  and to close the game first. A file is written whole or not at all (beside the old one, flushed,
  read back, renamed over it), so a failure leaves the old save.

## Building and running

```
cargo build -p sb4-launcher --release
target/release/sb4-launcher
```

If the checkout sits in a very deep folder, the Windows linker can fail with `LNK1104` because
intermediate file paths pass 260 characters. Point cargo's intermediate files somewhere short:

```
set CARGO_BUILD_BUILD_DIR=C:\b\sb4
```

On a first run from a development checkout the launcher starts with `<checkout>/extracted` as
the game folder when it holds a valid game.

Play saves the settings and starts `sb4-game --settings <path to settings.toml>`, or brings the
game to the front when it already runs, also one that an earlier launcher started. The game
program is looked for beside the launcher, then in a development checkout at
`game/target/<profile>/`. If it is not there, the launcher says so and still saves.

## Command line

```
--settings <file>              use this settings file instead of the default one
--silent                       do not open an audio device
--list-assets <folder> [text]  list what the launcher finds in an extracted game folder; with
                               [text], also list pictures, sound effects and waves matching it,
                               and the windows and pictures of matching layout archives
--dump-prompts <folder> <out> [<pack folder>]
                               write every button prompt picture on one sheet, at the game's
                               size and, with a built HD texture pack, at the pack's
--dump-assets <folder> <text> <out>
                               write matching pictures (PNG) and sounds (WAV) to <out>
--write-icon <folder> <out.ico>
                               write the game's picture of the player's ship as an icon file
--screenshot <file.png>        save a picture of the window, then quit
--page <name>                  open on home, files, music, updates, settings, or a settings page:
                               display, graphics, audio, controls
--updates-state <name>         show the Updates screen in one state (uptodate, norelease,
                               available, changes, checking, updating, done, failed, offline,
                               signin, interrupted, notcheckout)
--check-updates  --install-update
                               look for a new version, or look and install it, without a window
--play  --open-list <name>  --size <w>x<h>  --pointer <x>,<y>  --pointer-held
                               set up the window for a scripted screenshot
--nand <folder>  --dolphin <folder>  --save-list import|options|restore
--import-save <file>  --own-game-only
                               show the save screens in a screenshot: keep the save in another
                               storage folder, look for Dolphin's save only in this user folder,
                               open a list, import as if picked, and skip the look for game
                               programs started elsewhere
```

A scripted run (`--screenshot`) never opens dialogs: without a usable game folder it prints
what is missing and exits.

The program file's own icon (in Explorer and on the taskbar before the window opens) is made
from the player's game files too, so it is not in the repository: run
`sb4-launcher --write-icon <game folder> launcher/icon.ico`, and the next build puts it into
the program (`build.rs`, through `icon_resource.rs`). The game's program has the game's own
icon, its save file's (Mario and a Luma): `sb4-launcher --write-game-icon <game folder>
game/app/icon.ico`, then build the game (`game/app/build.rs`); its window shows it on the
taskbar. `sb4 build` writes both icons and builds each program with its own. Without those
files the programs have no icon of their own; the launcher's window still shows the ship. Both
icon files are git-ignored, and a file that already holds the same icon is left untouched, so
writing it again does not make Cargo build the program again.

## Choosing different game assets

The automatic choices can be replaced in `launcher-theme.toml`, next to `settings.toml`, using
the references `--list-assets` prints:

```toml
body_font = "LocalizeData/UsEnglish/LayoutData/Font.arc:MessageFont26.brfnt"
logo = "LayoutData/TitleLogo.arc:timg/MyTitleLogo.tpl#0"       # one picture instead of the layout
backdrop = ["ObjectData/GalaxySky.arc:GalaxySky.bdl#0"]        # tiled layers, back to front
music = "AudioRes/Stream/SMG2_mario_ship01_strm.ast"           # played instead of the chosen track

[sounds]
hover = "SE_SY_CURSOR_1"       # a sound effect, by the game's own name for it
select = "SE_SY_DECIDE_1"
back = "SE_SY_CANCEL_1"
play = "SE_SY_TITLE_BUTTON_A"
open = "SE_SY_PAUSE_ON"        # the settings menu popping up over the game (the game only)
```

## Code map

| Path | What it does |
|---|---|
| `crates/formats/` (outside the launcher, re-exported as `formats`) | Readers for the game's formats, shared with the game and its overlay; Yaz0, RARC and U8 come from `crates/assets`: Yaz0, RARC and U8 archives, GX textures, TPL, BTI and model textures, BRFNT fonts, BRLYT layouts, BCSV tables, MSBT text, AST music streams, wave tables and ADPCM, the sound bank and its sound-effect sequences |
| `src/gamefiles.rs` | Finds and checks the disc image, key file and extracted folder |
| `src/assets.rs` | Chooses the look, world skies, sounds and music from the game files; listing and dumping |
| `src/jukebox.rs` | The soundtrack list: album titles paired with the game's music streams |
| `src/ui/theme.rs` | Draws text, frames, fills, pictures, skies, logo and pointer from the game's pieces |
| `src/ui/widgets.rs` | The menu and the controls, assembled from those |
| `src/ui/mod.rs` | Colours, sounds and keyboard / gamepad navigation shared by every screen |
| `crates/look/src/settings.rs` (shared with the game) | The Settings screen: its menu of pages, the Display, Graphics, Audio and Controls pages, the binding prompt, the screens' layout |
| `crates/look/src/prompts.rs` (shared with the game) | The button prompts of Xbox pads, PlayStation pads, the keyboard and mouse and VR hand controllers, built from the game's button art and font |
| `crates/look/src/page.rs` (shared with the game) | Settings rows, drop-down lists, short messages, key hints, the VR page |
| `crates/look/src/monitors.rs` (shared with the game) | Real monitor modes, for the Display page |
| `src/pages.rs` | Home, Game Files and Music, and the launcher's side of Settings |
| `src/updates/` | Updating from GitHub: `logic.rs` (versions, what is new, the build's progress, programs moved aside), `git.rs` (asking GitHub through git, the refusals), `update.rs` (installing, the way back, the lock, the saved state), `screen.rs` (the Updates screen and its questions), `mod.rs` (the state and its threads) |
| `src/saves.rs` | The game's save: its layout and checks, finding, importing, backing up, restoring, exporting and deleting it, and the lists and questions of the Game Files screen |
| `src/state.rs` | What the screens edit: settings, focus, sky rotation, auto-save |
| `src/app.rs` | Start-up, the borderless window and its title strip, music jobs, overlays |
| `src/audio.rs` | Output mixing: crossfaded looping music and one-shot sound effects |
| `src/capture.rs` | Key, mouse and gamepad capture and menu moves |
| `src/click_tests.rs` | Drives the interface with synthetic clicks and keys and checks the settings |

Tests need game-shaped data, so they build a small folder of flat-colour test patterns in the
game's formats (`formats/encode.rs`, compiled for tests only). None of it is in the launcher.

Sound effects are played the way the game builds them: a few notes of a sampled instrument,
with the notes, instrument, samples and release time read from the sound bank. Only the
commands those short sequences use are understood; a sound that uses anything else is refused
rather than guessed at (`--list-assets <folder> SE_SY_` shows which are playable).
