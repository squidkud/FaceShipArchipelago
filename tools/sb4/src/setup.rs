//! `sb4 setup`: from a copy of the game to a launcher ready to play, in one program.
//!
//! Built with a release's source inside it (`SB4_SETUP_SOURCE` when it is compiled: see
//! `build.rs`), `sb4` is that release's setup program, and started with nothing (a double-click)
//! it runs this. Every question comes first, so that nobody has to wait by it: where Starship goes,
//! which copy of the game (a disc image or an extracted folder, found by itself beside the program
//! or in the usual folders), the Wii's common key for an encrypted image (checked against the
//! disc), what building needs that is missing (Rust; on Windows Microsoft's C++ build tools; on
//! Linux and macOS the system's packages), the optional parts and the shortcuts. Then it works on
//! its own: it installs what was agreed to, unpacks the source, puts the game's files in
//! `extracted/`, builds everything as `sb4 build` does, adds shortcuts and starts the launcher.
//! Run again, or a newer one, it updates the same folder and keeps the game's files, the choices
//! and the HD pack. In a checkout, `sb4 setup` does the same with the checkout's own source.
//!
//! The setup programs of a release are built with the `gui` feature: then the questions are asked
//! in a small window (`gui.rs`), which runs this, with the answers as options and `--yes` for the
//! installs agreed to there, and shows how far it has got.

use crate::build::command;
use crate::{AnyResult, Args, build, build_options, checkout_root, is_checkout, require_game};
use sb4_disc::{DiscHeader, PartitionInfo, PartitionKind, PartitionReader, load_key_file, open_image, read_partition_table};
use sb4_hd::choices::{Choices, Part};
use std::collections::BTreeSet;
use std::io::{BufRead, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(setup_source)]
const SOURCE: Option<&[u8]> = Some(include_bytes!(concat!(env!("OUT_DIR"), "/source.zip")));
#[cfg(not(setup_source))]
const SOURCE: Option<&[u8]> = None;

/// The release's tag, when the setup program was built (the release workflow sets it).
const RELEASE_TAG: Option<&str> = option_env!("SB4_SETUP_TAG");

/// Where this fork's updates come from: the folder is made a checkout of it, so that the launcher can update it.
const UPDATE_REPO: &str = "https://github.com/squidkud/FaceShipArchipelago.git";

/// Whether this program carries a release's source, and so is the setup program.
pub fn is_setup_program() -> bool {
    SOURCE.is_some()
}

/// The file in Starship's folder that lists the source files setup wrote, so that the next one
/// removes those a newer release no longer has, and nothing else.
const MANIFEST: &str = ".setup-files";

/// The disc images `sb4_disc` reads, by their names' endings.
pub(crate) const IMAGE_EXTENSIONS: &[&str] = &["iso", "wbfs", "ciso", "wia", "rvz"];

/// What the extracted game takes on the drive (1.3 GB), with a margin.
pub(crate) const GAME_GB: f64 = 2.0;

/// What a first install of Rust takes (the minimal profile and the build's caches), with a margin.
pub(crate) const RUST_GB: f64 = 1.5;

/// Microsoft's licence for its C++ build tools, which installing them accepts.
#[cfg(any(windows, feature = "gui"))]
pub(crate) const MICROSOFT_LICENCE: &str = "https://visualstudio.microsoft.com/license-terms/";

/// The oldest Rust that builds Starship: its dependencies need 1.95 (the HD pack builder's), and
/// its own code the 2024 edition's `let` chains.
const OLDEST_RUST: (u32, u32) = (1, 95);

/// Where text is wrapped.
const WIDTH: usize = 96;

/// Files a file manager leaves in folders, which do not make a folder kept.
const LITTER: &[&str] = &[".DS_Store", "Thumbs.db", "desktop.ini"];

/// What setup's window keeps of what setup printed, in Starship's folder.
pub(crate) const LOG: &str = "setup-log.txt";

/// A person typing at this program, or nobody: then every question takes its default, and
/// nothing is installed, unless the installs were agreed to beforehand (`--yes`, which the setup
/// window gives once its Install button is pressed).
struct Ask {
    can: bool,
    agreed: bool,
}

impl Ask {
    /// The answer to `question`, trimmed; `None` when nobody can answer.
    fn line(&self, question: &str) -> Option<String> {
        if !self.can {
            return None;
        }
        print!("{question} ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        match std::io::stdin().lock().read_line(&mut answer) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(answer.trim().to_string()),
        }
    }

    fn yes(&self, question: &str, default: bool) -> bool {
        let hint = if default { "[Y/n]" } else { "[y/N]" };
        loop {
            let Some(answer) = self.line(&format!("{question} {hint}")) else { return default };
            match answer.to_ascii_lowercase().as_str() {
                "" => return default,
                "y" | "yes" => return true,
                "n" | "no" => return false,
                _ => println!("Please answer y or n."),
            }
        }
    }

    /// A yes to install something on this PC: only from a person who answers (Enter is yes, as
    /// the question shows), never from nobody or the end of the input.
    fn install(&self, question: &str) -> bool {
        if self.agreed {
            println!("{question} Yes (agreed to beforehand).");
            return true;
        }
        loop {
            let Some(answer) = self.line(&format!("{question} [Y/n]")) else { return false };
            match answer.to_ascii_lowercase().as_str() {
                "" | "y" | "yes" => return true,
                "n" | "no" => return false,
                _ => println!("Please answer y or n."),
            }
        }
    }
}

fn say(text: &str) {
    println!("{}", build::wrap(text, WIDTH));
}

fn heading(text: &str) {
    println!("\n== {text}");
}

/// A copy of the game: an extracted folder (the one with `sys` in it), or a disc image.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Game {
    Folder(PathBuf),
    Image(PathBuf),
}

/// Something to install before building, agreed to while the questions were asked.
#[derive(Debug)]
pub(crate) enum Install {
    /// Visual Studio Build Tools with the C++ workload, through winget.
    #[cfg(windows)]
    BuildTools,
    /// The C++ tools added to the Visual Studio at this path, by its installer.
    #[cfg(windows)]
    CppIntoVisualStudio { path: String, workload: &'static str },
    /// The system's packages, with sudo: the program, then each command's arguments.
    #[cfg(target_os = "linux")]
    Packages { program: &'static str, commands: [&'static [&'static str]; 2] },
    /// Apple's command line tools: macOS installs them in a window of its own.
    #[cfg(target_os = "macos")]
    AppleTools,
    /// Homebrew's packages.
    #[cfg(target_os = "macos")]
    Brew { brew: PathBuf, names: Vec<&'static str> },
    /// Rust, through rustup's installer.
    Rust,
    /// A newer Rust, through the rustup already there.
    RustUpdate { rustup: PathBuf },
}

/// Everything, as the module says. `alone` is a start with no arguments (a double-click).
pub fn run(args: &Args, alone: bool) -> AnyResult<()> {
    let ask = Ask { can: build::on_a_terminal(), agreed: args.flags.contains_key("yes") };
    println!("FaceShip Archipelago {} setup", env!("CARGO_PKG_VERSION"));
    println!();
    say(
        "This is FaceShip Archipelago: FaceShip, the PC version of Super Mario Galaxy 2, with Archipelago multiworld \
         support. It builds on this PC from your own copy of the game: nothing of the game is downloaded, and \
         everything stays in one folder. Use a US copy of the game (game ID SB4E01): it is the only one that works. \
         The most reliable way is to extract the game first (in Dolphin: right-click the game, Properties, Filesystem, \
         Extract Entire Disc) and choose that folder here; a disc image works too. Rust, Git (for updates), the build's \
         libraries and any optional parts you choose come from the internet. The questions come first; then it works on its own, for about 15 minutes the first time (longer if \
         Rust or the build tools are installed first, and about 50 minutes more for the HD texture pack).",
    );
    if alone && !ask.can {
        say("Nobody can answer questions here, so every question takes its default, and nothing is installed.");
    }

    heading("Where FaceShip Archipelago goes");
    let (root, unpack, remember) = place(args, &ask)?;
    println!("Folder: {}", root.display());

    heading("Your game");
    let game = find_game(args, &ask, &root)?;
    let key = match &game {
        Game::Image(image) => key_for(image, args, &ask)?,
        Game::Folder(_) => None,
    };

    heading("What building needs");
    let installs = plan_installs(&ask)?;

    heading("Optional parts");
    let options = build_options(args)?;
    let had_choices = Choices::path(&root).is_file();
    let (mut choices, mut wanted, mut changed) =
        build::settle(&root, &options, ask.can, &mut std::io::stdin().lock(), &mut std::io::stdout(), &sb4_hd::choices::nvidia_card);
    if had_choices && !changed {
        // Chosen at an earlier setup: kept, unless the player wants to change them (to add the
        // HD texture pack, say).
        println!("As chosen before (kept in hd/choices.txt).");
        if ask.yes("Change which optional parts are built?", false) {
            let parts: Vec<Part> = Part::ALL.into_iter().filter(|part| build::KITS || !part.is_kit()).collect();
            for (part, on) in build::ask(&parts, &wanted, &mut std::io::stdin().lock(), &mut std::io::stdout()) {
                choices.set(part, on);
            }
            wanted = choices.wanted(&root, sb4_hd::choices::nvidia_card());
            changed = true;
        }
    } else if !changed {
        let parts: Vec<String> = Part::ALL
            .into_iter()
            .filter(|part| build::KITS || !part.is_kit())
            .map(|part| format!("{}: {}", part.title(), if wanted.get(part) { "yes" } else { "no" }))
            .collect();
        println!("Built as they come: {}.", parts.join("; "));
    }
    let shortcuts = cfg!(windows) && !args.flags.contains_key("no-shortcuts") && ask.yes("Put FaceShip Archipelago on the desktop and in the Start menu?", true);

    // Room for all of it, before any of it starts.
    let mut need = build::needed_gb(&root, &wanted);
    if !matches!(&game, Game::Folder(dir) if dir.starts_with(root.join("extracted"))) {
        need += GAME_GB;
    }
    if installs.iter().any(|install| matches!(install, Install::Rust)) {
        need += RUST_GB;
    }
    if let Some(free) = build::free_space_gb(&root)
        && free < need
    {
        return Err(format!(
            "there is not enough room on the drive: {free:.1} GB free, and this needs about {need:.1} GB. Free some space, or choose a folder on another drive, and run setup again"
        )
        .into());
    }

    println!();
    say("That is all the questions. The rest works on its own.");
    std::fs::create_dir_all(&root)?;

    if !installs.is_empty() {
        heading("Installing what building needs");
        for install in &installs {
            install.run()?;
        }
    }
    check_rust()?;

    if unpack {
        heading("FaceShip Archipelago's source");
        unpack_source(&root)?;
        if remember {
            remember_folder(&root);
        }
    }
    if unpack && let Err(e) = link_updates(&root) {
        println!("note: the launcher will not be able to update this folder ({e}).");
    }
    if changed && let Err(e) = choices.write(&root) {
        println!("note: your choices could not be kept ({e}); the build asks again");
    }

    heading("The game's files");
    let folder = put_game(&root, &game, key.as_ref())?;

    heading("Building");
    build::build(&root, &folder, &options)?;

    if shortcuts {
        add_shortcuts(&root);
    }
    heading("Done");
    let launcher = launcher_path(&root);
    let later = if cfg!(windows) && shortcuts {
        "the FaceShip Archipelago Launcher shortcut on the desktop or in the Start menu, or "
    } else if cfg!(target_os = "linux") && !args.flags.contains_key("no-desktop") {
        "FaceShip Archipelago Launcher in the desktop's app menu, or "
    } else {
        ""
    };
    println!("To play later, start {later}{}", launcher.display());
    say(
        "To update FaceShip Archipelago, open the launcher and use its Updates page: it fetches the new version from \
         github.com/squidkud/FaceShipArchipelago and rebuilds, keeping your game's files, your choices and the HD pack. To add \
         or leave out an optional part, run this setup program again and change them.",
    );
    if let Some(missing) = missing_to_play(&root) {
        say(&format!("The launcher is not started: {missing}"));
    } else if launcher.exists() && !args.flags.contains_key("no-start") {
        match start_launcher(&launcher, &root) {
            Ok(()) => say("The launcher is starting: choose your controls there and press Play."),
            Err(e) => println!("note: the launcher could not be started ({e}); start it from {}", launcher.display()),
        }
    }
    Ok(())
}

/// Git, where it can be run from.
fn find_git() -> Option<PathBuf> {
    let works = |program: &Path| command(program).arg("--version").output().is_ok_and(|o| o.status.success());
    let mut places = vec![PathBuf::from("git")];
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let base = PathBuf::from(base);
                places.push(base.join("Git").join("cmd").join("git.exe"));
                places.push(base.join("Programs").join("Git").join("cmd").join("git.exe"));
            }
        }
    }
    places.into_iter().find(|p| works(p))
}

/// Makes the folder a git checkout of this fork at the release's tag (the files are the tag's own), so that the
/// launcher's Updates page can update it. Installs Git first on Windows where it is missing.
fn link_updates(root: &Path) -> Result<(), String> {
    let Some(tag) = RELEASE_TAG.filter(|t| !t.is_empty()) else { return Ok(()) };
    if root.join(".git").exists() {
        return Ok(());
    }
    let git = match find_git() {
        Some(git) => git,
        None => {
            #[cfg(windows)]
            {
                println!("Installing Git (for updates), through winget.");
                let _ = command("winget")
                    .args(["install", "--id", "Git.Git", "--exact", "--source", "winget", "--silent"])
                    .args(["--accept-package-agreements", "--accept-source-agreements"])
                    .status();
            }
            find_git().ok_or("Git is not installed: install it from git-scm.com, then run this setup program again")?
        }
    };
    let run = |args: &[&str]| -> Result<String, String> {
        let output = command(&git).current_dir(root).args(args).stdin(Stdio::null()).output().map_err(|e| format!("git could not start: {e}"))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            Err(format!("git {} failed: {}", args.first().copied().unwrap_or(""), String::from_utf8_lossy(&output.stderr).trim()))
        }
    };
    run(&["init", "-q", "-b", "main"])?;
    run(&["remote", "add", "origin", UPDATE_REPO])?;
    let tag_ref = format!("+refs/tags/{tag}:refs/tags/{tag}");
    run(&["fetch", "--quiet", "origin", "+refs/heads/main:refs/remotes/origin/main", &tag_ref])?;
    let commit = run(&["rev-parse", &format!("refs/tags/{tag}^{{commit}}")])?;
    run(&["update-ref", "HEAD", &commit])?;
    // The index from that commit; the files stay as they are.
    run(&["reset", "-q"])?;
    println!("Updates: this folder follows {UPDATE_REPO} (at {tag}).");
    Ok(())
}

/// The program that plays: the launcher, or on macOS the app the build makes (the launcher and
/// the game in one).
pub(crate) fn launcher_path(root: &Path) -> PathBuf {
    let release = root.join("target").join("release");
    let app = release.join("Starship.app");
    if cfg!(target_os = "macos") && app.is_dir() {
        return app;
    }
    release.join(format!("sb4-launcher{}", std::env::consts::EXE_SUFFIX))
}

/// Waits for Enter where a person started this program with nothing, so that the window it opened
/// does not close before what it says is read.
pub fn pause() {
    if build::on_a_terminal() {
        print!("\nPress Enter to finish.");
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().lock().read_line(&mut String::new());
    }
}

// ---------------------------------------------------------------------------------------------
// Where Starship goes
// ---------------------------------------------------------------------------------------------

/// The folder Starship goes in, whether this program's source is to be unpacked there, and
/// whether the folder was chosen here (and so is remembered for the next setup).
fn place(args: &Args, ask: &Ask) -> AnyResult<(PathBuf, bool, bool)> {
    if SOURCE.is_none() {
        if args.flags.contains_key("out") {
            return Err("--out is for the setup program: a checkout is built where it is".into());
        }
        let root = checkout_root()?;
        println!("This checkout's own source is built.");
        return Ok((root, false, false));
    }
    let (chosen, remember) = match args.flags.get("out") {
        Some(dir) => (absolute(Path::new(dir)), false),
        None => {
            let suggested = suggested_folder();
            let typed = ask.line(&format!("FaceShip Archipelago goes in {}.\nPress Enter for that, or type (or drag in) another folder:", suggested.display()));
            match typed {
                Some(typed) if !typed.is_empty() => (absolute(Path::new(&unquote(&typed))), true),
                _ => (suggested, ask.can),
            }
        }
    };
    let (root, unpack) = resolve_folder(&chosen)?;
    if !unpack {
        println!("That is a git checkout of FaceShip Archipelago: its own source is built, and nothing is unpacked into it.");
        return Ok((root, false, false));
    }
    Ok((root, true, remember))
}

/// Where Starship goes unless the player says otherwise: beside this program when it is in a
/// Starship folder already, else where the last setup put it, else Starship in the home folder.
pub(crate) fn suggested_folder() -> PathBuf {
    let here = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    here.filter(|dir| is_install(dir))
        .or_else(|| remembered_folder().filter(|dir| is_install(dir)))
        .unwrap_or_else(|| home().join("FaceShipArchipelago"))
}

/// The folder Starship really goes in for a chosen one, and whether the source is unpacked there
/// (not into a git checkout of Starship, which is built as it is). A folder with other things in
/// it gets Starship in a folder of its own.
pub(crate) fn resolve_folder(chosen: &Path) -> Result<(PathBuf, bool), String> {
    let mut root = chosen.to_path_buf();
    if root.join(".git").exists() && is_checkout(&root) {
        return Ok((root, false));
    }
    // Litter, and the log of a setup that stopped before it unpacked anything, leave a folder
    // empty.
    let full = |dir: &Path| {
        dir.is_dir()
            && !is_install(dir)
            && std::fs::read_dir(dir).is_ok_and(|entries| entries.flatten().any(|entry| {
                let name = entry.file_name();
                name != LOG && !LITTER.iter().any(|litter| name == *litter)
            }))
    };
    if full(&root) {
        root = root.join("FaceShipArchipelago");
        if full(&root) {
            return Err(format!("{} has other things in it: choose another folder", root.display()));
        }
    }
    if root.is_file() {
        return Err(format!("{} is a file, not a folder: choose a folder for FaceShip Archipelago", root.display()));
    }
    Ok((root, true))
}

/// A folder Starship was put in before, by setup (even an unpacking that was stopped) or as a
/// checkout.
pub(crate) fn is_install(dir: &Path) -> bool {
    is_checkout(dir) || dir.join(MANIFEST).is_file()
}

fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// The file where setup keeps the folder it put Starship in, beside the settings.
fn remembered_file() -> Option<PathBuf> {
    let dir = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"))
    };
    Some(dir.join("sb4-recomp").join("setup-folder.txt"))
}

fn remembered_folder() -> Option<PathBuf> {
    let text = std::fs::read_to_string(remembered_file()?).ok()?;
    Some(PathBuf::from(text.trim())).filter(|p| p.is_absolute())
}

pub(crate) fn remember_folder(root: &Path) {
    if let Some(file) = remembered_file() {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, root.to_string_lossy().as_bytes());
    }
}

fn absolute(path: &Path) -> PathBuf {
    let path = match path.strip_prefix("~") {
        Ok(rest) if !cfg!(windows) => home().join(rest),
        _ => path.to_path_buf(),
    };
    std::path::absolute(&path).unwrap_or(path)
}

/// A path as a terminal pastes it when a file is dragged in: in quotes (Windows, and macOS for
/// some names), with `& ` before it (PowerShell), or with its spaces and signs escaped by
/// backslashes (macOS and Linux terminals).
fn unquote(typed: &str) -> String {
    let mut text = typed.trim();
    if let Some(rest) = text.strip_prefix("& ") {
        text = rest.trim();
    }
    for quote in ['"', '\''] {
        if text.len() >= 2 && text.starts_with(quote) && text.ends_with(quote) {
            return text[1..text.len() - 1].to_string();
        }
    }
    if cfg!(windows) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            c => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The game
// ---------------------------------------------------------------------------------------------

/// What `path` is, as a copy of this game: an error that says why when it is not one.
pub(crate) fn identify(path: &Path) -> Result<Game, String> {
    if path.is_dir() {
        let dir = [path.to_path_buf(), path.join("DATA")]
            .into_iter()
            .find(|dir| dir.join("sys").join("main.dol").is_file() && dir.join("sys").join("boot.bin").is_file())
            .ok_or_else(|| format!("{} is not an extracted game folder (it has no sys/main.dol)", path.display()))?;
        let mut id = [0u8; 6];
        std::fs::File::open(dir.join("sys").join("boot.bin"))
            .and_then(|mut f| f.read_exact(&mut id))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        require_game(&String::from_utf8_lossy(&id), &path.display().to_string()).map_err(|e| e.to_string())?;
        return Ok(Game::Folder(dir));
    }
    if !path.is_file() {
        return Err(format!("{} was not found", path.display()));
    }
    let mut image = open_image(path).map_err(|e| format!("{} can't be read as a disc image: {e}", path.display()))?;
    let header = DiscHeader::read(image.as_mut()).map_err(|e| format!("{} can't be read as a disc image: {e}", path.display()))?;
    require_game(&header.game_id, &path.display().to_string()).map_err(|e| e.to_string())?;
    Ok(Game::Image(path.to_path_buf()))
}

/// Copies of the game where a player keeps such things: beside this program, in the folder it
/// was started from, and in Downloads, the desktop, Documents and the home folder (not below them).
pub(crate) fn found_games() -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        places.push(dir);
    }
    places.extend(std::env::current_dir().ok());
    let home = home();
    places.extend(["Downloads", "Desktop", "Documents"].iter().map(|name| home.join(name)));
    places.push(home);
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for place in places {
        if !seen.insert(place.clone()) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&place) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let image = path.is_file()
                && path.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|known| e.eq_ignore_ascii_case(known)));
            let folder = path.is_dir() && (path.join("sys").join("boot.bin").is_file() || path.join("DATA").join("sys").join("boot.bin").is_file());
            if (image || folder) && identify(&path).is_ok() && !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

/// The game's files where setup puts them in `root`, as setup put them or as Dolphin did (`DATA`).
pub(crate) fn extracted_game(root: &Path) -> Option<PathBuf> {
    let have = root.join("extracted");
    match identify(&have) {
        Ok(Game::Folder(dir)) if dir.starts_with(&have) => Some(dir),
        _ => None,
    }
}

fn find_game(args: &Args, ask: &Ask, root: &Path) -> AnyResult<Game> {
    if let Some(dir) = extracted_game(root) {
        println!("Your game's files are in {} already.", root.join("extracted").display());
        return Ok(Game::Folder(dir));
    }
    if let Some(given) = args.positional.first() {
        let game = identify(&absolute(Path::new(given)))?;
        println!("The game: {given}");
        return Ok(game);
    }
    let found = found_games();
    match found.len() {
        0 => {}
        1 => {
            if ask.yes(&format!("Found your game: {}\nUse it?", found[0].display()), true) {
                return Ok(identify(&found[0])?);
            }
        }
        _ => {
            println!("Found these copies of the game:");
            for (i, path) in found.iter().enumerate() {
                println!("  {}. {}", i + 1, path.display());
            }
            loop {
                let Some(answer) = ask.line("Which one? Type its number (Enter for 1, or 0 for another):") else { return Ok(identify(&found[0])?) };
                match answer.parse::<usize>() {
                    _ if answer.is_empty() => return Ok(identify(&found[0])?),
                    Ok(0) => break,
                    Ok(n) if n <= found.len() => return Ok(identify(&found[n - 1])?),
                    _ => println!("Please type a number from 0 to {}.", found.len()),
                }
            }
        }
    }
    if found.is_empty() {
        say("No copy of the game was found beside this program or in your Downloads, Desktop or Documents.");
    }
    loop {
        let question = "Drag your disc image (ISO, WBFS, CISO, WIA or RVZ) or extracted game folder into this window, then press Enter:";
        let Some(typed) = ask.line(question) else {
            return Err("no copy of the game was found: put your disc image beside this program and run it again, or give it as `sb4 setup <disc image>`".into());
        };
        if typed.is_empty() {
            return Err("setup stopped: no game was given".into());
        }
        match identify(&absolute(Path::new(&unquote(&typed)))) {
            Ok(game) => return Ok(game),
            Err(e) => println!("{e}. Try again, or press Enter alone to stop."),
        }
    }
}

/// Whether `key` opens the image's game partition: opening it checks the decrypted data against
/// the partition's own header, so a wrong key is told at once, not half way through extracting.
fn key_opens(image: &Path, key: &[u8; 16]) -> bool {
    let check = || -> Result<(), sb4_disc::Error> {
        let mut disc = open_image(image)?;
        let header = DiscHeader::read(disc.as_mut())?;
        let entries = read_partition_table(disc.as_mut())?;
        let entry = entries
            .iter()
            .find(|entry| entry.kind == PartitionKind::Data)
            .ok_or_else(|| sb4_disc::Error::Format("no game data partition".into()))?;
        let info = PartitionInfo::read(disc.as_mut(), *entry)?;
        PartitionReader::open(disc.as_mut(), &header, &info, Some(key))?;
        Ok(())
    };
    check().is_ok()
}

/// What to do about an encrypted image with no key.
const NO_KEY: &str = "this disc image is encrypted and needs the Wii's common key, which FaceShip Archipelago does not include. Put the key file \
    beside the image (with \"key\" in its name) and run setup again, or give it as --common-key <file>. Or make an RVZ \
    image of the game with Dolphin (right-click it, Convert File): an RVZ image needs no key";

/// Whether an image keeps the game encrypted (ISO, WBFS, CISO), and so needs the common key.
pub(crate) fn needs_key(image: &Path) -> AnyResult<bool> {
    let mut disc = open_image(image)?;
    let header = DiscHeader::read(disc.as_mut())?;
    Ok(!header.encryption_disabled && !disc.keeps_decrypted())
}

/// A key file beside the image or this program: a small file with "key" in its name that opens
/// the disc.
pub(crate) fn find_key_file(image: &Path) -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = image.parent().map(Path::to_path_buf).into_iter().collect();
    places.extend(std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)));
    for place in places {
        let Ok(entries) = std::fs::read_dir(&place) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let small = entry.metadata().is_ok_and(|m| m.is_file() && m.len() <= 128);
            if small
                && name.contains("key")
                && let Ok(key) = load_key_file(&path)
                && key_opens(image, &key)
            {
                return Some(path);
            }
        }
    }
    None
}

/// Whether the key in `file` opens the image: an error that says why not.
pub(crate) fn check_key_file(image: &Path, file: &Path) -> Result<(), String> {
    match load_key_file(file) {
        Ok(key) if key_opens(image, &key) => Ok(()),
        Ok(_) => Err("that key does not open this disc image: it is not the Wii's common key".into()),
        Err(e) => Err(format!("that key file can't be used: {e}")),
    }
}

/// The Wii's common key, for an image that keeps the game encrypted (ISO, WBFS, CISO): given,
/// found beside the image or this program (a small file with "key" in its name that opens the
/// disc), or dragged in.
fn key_for(image: &Path, args: &Args, ask: &Ask) -> AnyResult<Option<[u8; 16]>> {
    if !needs_key(image)? {
        return Ok(None);
    }
    if let Some(file) = args.flags.get("common-key") {
        let key = load_key_file(Path::new(file))?;
        if !key_opens(image, &key) {
            return Err(format!("the key in {file} does not open this disc image: it is not the Wii's common key").into());
        }
        return Ok(Some(key));
    }
    if let Some(path) = find_key_file(image) {
        println!("The common key: {}", path.display());
        return Ok(Some(load_key_file(&path)?));
    }
    say(
        "This disc image keeps the game encrypted, so reading it needs the Wii's common key, which FaceShip Archipelago does not \
         include. (An RVZ or WIA image made with Dolphin needs no key.)",
    );
    loop {
        let Some(typed) = ask.line("Drag the key file (16 bytes, or 32 hex digits in a text file) into this window, then press Enter:") else {
            return Err(NO_KEY.into());
        };
        if typed.is_empty() {
            return Err(NO_KEY.into());
        }
        let file = absolute(Path::new(&unquote(&typed)));
        match check_key_file(image, &file) {
            Ok(()) => return Ok(Some(load_key_file(&file)?)),
            Err(e) => println!("T{}. Try again, or press Enter alone to stop.", e.strip_prefix('t').unwrap_or(&e)),
        }
    }
}

/// Puts the game's files in `<root>/extracted`, from the image or the folder: built in a
/// `.partial` folder first, which becomes `extracted` once whole.
fn put_game(root: &Path, game: &Game, key: Option<&[u8; 16]>) -> AnyResult<PathBuf> {
    let dest = root.join("extracted");
    if let Game::Folder(dir) = game
        && dir.starts_with(&dest)
    {
        println!("Already there.");
        return Ok(dir.clone());
    }
    if dest.exists() {
        // Something that is not a whole game folder: kept, under another name.
        let empty = std::fs::read_dir(&dest).is_ok_and(|mut d| d.next().is_none());
        if empty {
            std::fs::remove_dir(&dest)?;
        } else {
            let aside = (1..).map(|n| root.join(format!("extracted.old-{n}"))).find(|p| !p.exists()).expect("a free name");
            std::fs::rename(&dest, &aside)?;
            println!("{} was not a whole game folder: it is kept as {} (yours to delete).", dest.display(), aside.display());
        }
    }
    let partial = root.join("extracted.partial");
    let marker = partial.join(".sb4-setup-partial");
    if partial.exists() {
        let ours = marker.is_file() || std::fs::read_dir(&partial).is_ok_and(|mut d| d.next().is_none());
        if !ours {
            return Err(format!("{} is in the way: move or remove it, and run setup again", partial.display()).into());
        }
        std::fs::remove_dir_all(&partial)?;
    }
    std::fs::create_dir_all(&partial)?;
    std::fs::write(&marker, b"")?;
    let mut shown = usize::MAX;
    let mut progress = |done: usize, total: usize| {
        let percent = (done * 100).checked_div(total).unwrap_or(100);
        if percent / 5 != shown {
            shown = percent / 5;
            print!("\r  {percent}%");
            let _ = std::io::stdout().flush();
        }
    };
    match game {
        Game::Image(image) => {
            println!("Extracting {} ...", image.display());
            sb4_disc::extract_image(image, key, &partial, |done, total, _| {
                progress(done, total);
                Ok(())
            })?;
        }
        Game::Folder(dir) => {
            println!("Copying {} ...", dir.display());
            let mut files = Vec::new();
            list_files(dir, &mut files)?;
            for (i, file) in files.iter().enumerate() {
                let to = partial.join(file.strip_prefix(dir)?);
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(file, &to).map_err(|e| sb4_kits::net::file_error(&to, &e))?;
                progress(i + 1, files.len());
            }
        }
    }
    println!();
    std::fs::remove_file(&marker)?;
    std::fs::rename(&partial, &dest)?;
    println!("The game's files are in {}.", dest.display());
    Ok(dest)
}

fn list_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            list_files(&entry.path(), out)?;
        } else {
            out.push(entry.path());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// What building needs
// ---------------------------------------------------------------------------------------------

/// What is missing for the build, each install asked about now and done once every question is
/// answered. A missing part that nobody agrees to install stops setup here, before anything is
/// done, where the build could not go without it.
fn plan_installs(ask: &Ask) -> AnyResult<Vec<Install>> {
    let mut installs = Vec::new();
    #[cfg(windows)]
    installs.extend(plan_build_tools(ask)?);
    #[cfg(target_os = "linux")]
    installs.extend(plan_packages(ask));
    #[cfg(target_os = "macos")]
    installs.extend(plan_mac(ask)?);
    installs.extend(plan_rust(ask)?);
    Ok(installs)
}

/// What building needs that is missing, as setup's window shows it before Install is pressed
/// (which agrees to them): an error when something is missing that setup cannot install.
#[cfg(feature = "gui")]
pub(crate) fn planned_installs() -> AnyResult<Vec<Install>> {
    plan_installs(&Ask { can: false, agreed: true })
}

#[cfg(feature = "gui")]
impl Install {
    /// What this install is, in a few words.
    pub(crate) fn describe(&self) -> String {
        match self {
            #[cfg(windows)]
            Install::BuildTools => "Microsoft's C++ build tools (about 5 GB)".into(),
            #[cfg(windows)]
            Install::CppIntoVisualStudio { .. } => "the C++ tools for your Visual Studio".into(),
            #[cfg(target_os = "linux")]
            Install::Packages { program, .. } => format!("the system's packages for building (with {program})"),
            #[cfg(target_os = "macos")]
            Install::AppleTools => "Apple's command line tools".into(),
            #[cfg(target_os = "macos")]
            Install::Brew { names, .. } => format!("Homebrew's {}", names.join(", ")),
            Install::Rust => "Rust (about 1 GB)".into(),
            Install::RustUpdate { .. } => "a newer Rust".into(),
        }
    }

    /// Whether installing this accepts Microsoft's licence.
    pub(crate) fn is_microsoft(&self) -> bool {
        #[cfg(windows)]
        if matches!(self, Install::BuildTools | Install::CppIntoVisualStudio { .. }) {
            return true;
        }
        false
    }
}

impl Install {
    fn run(&self) -> AnyResult<()> {
        match self {
            #[cfg(windows)]
            Install::BuildTools => {
                let workload = "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended";
                let status = command("winget")
                    .args(["install", "--id", "Microsoft.VisualStudio.2022.BuildTools", "--exact", "--source", "winget"])
                    .args(["--accept-package-agreements", "--accept-source-agreements", "--override", workload])
                    .status();
                if let Err(e) = status {
                    return Err(format!("winget could not start: {e}. {}", cpp_by_hand()).into());
                }
                if !msvc_found() {
                    return Err(format!("the C++ build tools were not installed. {}", cpp_by_hand()).into());
                }
                println!("Microsoft C++ build tools: installed.");
            }
            #[cfg(windows)]
            Install::CppIntoVisualStudio { path, workload } => {
                let status = command(vs_installer_dir().join("setup.exe"))
                    .args(["modify", "--installPath", path, "--add", workload, "--includeRecommended", "--passive", "--norestart"])
                    .status();
                if let Err(e) = status {
                    return Err(format!("the Visual Studio Installer could not start: {e}. {}", cpp_by_hand()).into());
                }
                if !msvc_found() {
                    return Err(format!("the C++ tools were not added to Visual Studio. {}", cpp_by_hand()).into());
                }
                println!("Microsoft C++ build tools: added.");
            }
            #[cfg(target_os = "linux")]
            Install::Packages { program, commands } => {
                let lines: Vec<String> = commands.iter().map(|args| format!("{program} {}", args.join(" "))).collect();
                if !build::on_a_terminal() && on_path("pkexec").is_some() {
                    // No terminal for sudo to ask in (setup's window): the desktop asks for the
                    // password in a window of its own, once for both.
                    let script = lines.join("; ");
                    let ok = command("pkexec").args(["sh", "-c", &script]).status().is_ok_and(|s| s.success());
                    if !ok {
                        println!("`{script}` did not succeed.");
                    }
                } else {
                    for (args, line) in commands.iter().zip(&lines) {
                        let ok = command("sudo").arg(program).args(*args).status().is_ok_and(|s| s.success());
                        if !ok {
                            println!("`sudo {line}` did not succeed.");
                        }
                    }
                }
                if !linux_library("libSDL3.so.0") {
                    say(
                        "SDL 3 is still missing (Ubuntu 24.04 and older have no package of it). The game needs SDL 3.2 or \
                         newer: build it from https://github.com/libsdl-org/SDL/releases and install it. The build goes on.",
                    );
                }
            }
            #[cfg(target_os = "macos")]
            Install::AppleTools => {
                let _ = command("xcode-select").arg("--install").status();
                return Err("macOS is installing Apple's command line tools in a window of its own: once that is done, run setup again".into());
            }
            #[cfg(target_os = "macos")]
            Install::Brew { brew, names } => {
                let ok = command(brew).arg("install").args(names).status().is_ok_and(|s| s.success());
                if !ok {
                    return Err(format!("`brew install {}` did not succeed: run it in Terminal, then run setup again", names.join(" ")).into());
                }
            }
            Install::Rust => install_rust()?,
            Install::RustUpdate { rustup } => {
                let ok = command(rustup).args(["update", "stable"]).status().is_ok_and(|s| s.success());
                if !ok {
                    return Err("`rustup update stable` did not succeed: run it in a terminal, then run setup again".into());
                }
            }
        }
        Ok(())
    }
}

/// The host's name for rustup's installer.
fn rustup_target() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        _ => return None,
    })
}

/// The checksum a `.sha256` file gives (its first word), when it is one.
fn sha256_in(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?.to_ascii_lowercase();
    (word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit())).then_some(word)
}

/// A program of Rust's: on the path, or in rustup's own folder (`~/.cargo/bin`).
fn rust_program(name: &str) -> Option<PathBuf> {
    build::find_on_path(name, std::env::var_os("PATH").as_deref()).or_else(|| {
        let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".cargo"));
        build::find_on_path(name, Some(home.join("bin").as_os_str()))
    })
}

/// Rust's version as `rustc --version` says it, `rustc 1.95.0 (…)`.
fn rust_version(text: &str) -> Option<(u32, u32)> {
    let mut numbers = text.split_whitespace().nth(1)?.split('.');
    Some((numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?))
}

fn installed_rust() -> Option<(u32, u32)> {
    let out = command(rust_program("rustc")?).arg("--version").output().ok()?;
    rust_version(&String::from_utf8_lossy(&out.stdout))
}

fn plan_rust(ask: &Ask) -> AnyResult<Option<Install>> {
    let (major, minor) = OLDEST_RUST;
    if build::cargo_found() {
        let Some(version) = installed_rust().filter(|version| *version < OLDEST_RUST) else {
            println!("Rust: found.");
            return Ok(None);
        };
        println!("Rust {}.{} is here, and FaceShip Archipelago needs {major}.{minor} or newer.", version.0, version.1);
        let Some(rustup) = rust_program("rustup") else {
            return Err(format!(
                "this Rust is too old and did not come with rustup: remove it (your system's Rust package), then run setup again to install Rust {major}.{minor} or newer through rustup"
            )
            .into());
        };
        if !ask.install("Update Rust now (rustup update stable)?") {
            return Err(format!("Rust {major}.{minor} or newer is needed: run `rustup update stable`, then run setup again").into());
        }
        return Ok(Some(Install::RustUpdate { rustup }));
    }
    say(
        "Rust, the language FaceShip Archipelago is written in, is needed to build it. Its installer, rustup, comes from rust-lang.org: \
         it puts Rust in your user folder (about 1 GB) and adds it to your PATH.",
    );
    if !ask.install("Install Rust now?") {
        return Err("Rust is needed to build the game: install it from https://rustup.rs and run setup again".into());
    }
    rustup_target().ok_or("rustup has no installer for this system: install Rust from https://rustup.rs and run setup again")?;
    Ok(Some(Install::Rust))
}

/// Rust, installed by rustup's installer from rust-lang.org, checked against the checksum
/// rust-lang.org gives for it. It is downloaded into a new folder of its own (made new, and on
/// Linux and macOS only for this user, so that nobody else can swap the file), and run from there.
fn install_rust() -> AnyResult<()> {
    let target = rustup_target().ok_or("rustup has no installer for this system")?;
    let file = format!("rustup-init{}", std::env::consts::EXE_SUFFIX);
    let url = format!("https://static.rust-lang.org/rustup/dist/{target}/{file}");
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("starship-setup-{}-{nanos}", std::process::id()));
    #[allow(unused_mut)] // the folder is set to this user only where there are such modes
    let mut folder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        folder.mode(0o700);
    }
    folder.create(&dir).map_err(|e| format!("a folder for the Rust installer could not be made ({}): {e}", dir.display()))?;
    let result = (|| -> AnyResult<()> {
        let (init, sums) = (dir.join(&file), dir.join(format!("{file}.sha256")));
        println!("Downloading {url} ...");
        sb4_kits::net::download_capped(&format!("{url}.sha256"), &sums, 4096)?;
        sb4_kits::net::download_capped(&url, &init, 64 << 20)?;
        let want = std::fs::read_to_string(&sums).ok().and_then(|text| sha256_in(&text));
        let got = {
            use sha2::{Digest, Sha256};
            Sha256::digest(std::fs::read(&init)?).iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        if want.as_deref() != Some(got.as_str()) {
            return Err("the Rust installer did not match the checksum rust-lang.org gives for it, so it was not run: try again, or install Rust from https://rustup.rs".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&init, std::fs::Permissions::from_mode(0o700))?;
        }
        let status = command(&init).args(["-y", "--profile", "minimal", "--default-toolchain", "stable"]).status();
        match status {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!("the Rust installer stopped ({status}): install Rust from https://rustup.rs and run setup again").into()),
            Err(e) => Err(format!("the Rust installer could not start: {e}").into()),
        }
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    println!("Rust: installed.");
    Ok(())
}

/// After the installs: cargo, and a new enough Rust, are there.
fn check_rust() -> AnyResult<()> {
    if !build::cargo_found() {
        return Err("Rust's cargo was not found: install Rust from https://rustup.rs (or open a new window), then run setup again".into());
    }
    let (major, minor) = OLDEST_RUST;
    if let Some(version) = installed_rust()
        && version < OLDEST_RUST
    {
        return Err(format!("Rust {}.{} is here, and FaceShip Archipelago needs {major}.{minor} or newer: run `rustup update stable`, then run setup again", version.0, version.1).into());
    }
    Ok(())
}

#[cfg(windows)]
fn vs_installer_dir() -> PathBuf {
    let programs = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
    programs.join("Microsoft Visual Studio").join("Installer")
}

/// What vswhere says of the newest Visual Studio with `requires` (none: any), as asked.
#[cfg(windows)]
fn vswhere(requires: Option<&str>, property: &str) -> Option<String> {
    let mut vswhere = command(vs_installer_dir().join("vswhere.exe"));
    vswhere.args(["-latest", "-products", "*"]);
    if let Some(component) = requires {
        vswhere.args(["-requires", component]);
    }
    let out = vswhere.args(["-property", property]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// Whether Microsoft's C++ build tools (the compiler, the linker and the Windows SDK, which
/// Rust needs on Windows) are installed, as the Visual Studio Installer's vswhere reports.
#[cfg(windows)]
fn msvc_found() -> bool {
    vswhere(Some("Microsoft.VisualStudio.Component.VC.Tools.x86.x64"), "installationPath").is_some()
}

#[cfg(windows)]
fn cpp_by_hand() -> &'static str {
    "Install Visual Studio Build Tools with \"Desktop development with C++\" from https://visualstudio.microsoft.com/visual-cpp-build-tools/, then run setup again"
}

#[cfg(windows)]
fn plan_build_tools(ask: &Ask) -> AnyResult<Option<Install>> {
    if msvc_found() {
        println!("Microsoft C++ build tools: found.");
        return Ok(None);
    }
    let licence = format!("Saying yes accepts Microsoft's licence for them ({MICROSOFT_LICENCE}).");
    // A Visual Studio without its C++ tools: they are added to it, by its own installer.
    if let Some(path) = vswhere(None, "installationPath") {
        let build_tools = vswhere(None, "productId").is_some_and(|id| id.ends_with("BuildTools"));
        let workload = if build_tools { "Microsoft.VisualStudio.Workload.VCTools" } else { "Microsoft.VisualStudio.Workload.NativeDesktop" };
        say(&format!(
            "Visual Studio is installed ({path}) without its C++ tools, which the game is compiled with. Its installer can add \
             them (\"Desktop development with C++\", a few GB); Windows asks to let it make changes. {licence}"
        ));
        if !ask.install("Add them now?") {
            return Err(cpp_by_hand().into());
        }
        return Ok(Some(Install::CppIntoVisualStudio { path, workload }));
    }
    say(&format!(
        "The game is compiled with Microsoft's C++ build tools (Visual Studio Build Tools: the compiler, the linker and the \
         Windows SDK, about 5 GB), free and installed by Windows' own winget; Windows asks to let the installer make \
         changes. {licence}"
    ));
    if !ask.install("Install them now?") {
        return Err(cpp_by_hand().into());
    }
    if command("winget").arg("--version").stdout(Stdio::null()).status().is_err() {
        return Err(format!("winget is not on this PC. {}", cpp_by_hand()).into());
    }
    Ok(Some(Install::BuildTools))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn on_path(name: &str) -> Option<PathBuf> {
    build::find_on_path(name, std::env::var_os("PATH").as_deref())
}

#[cfg(target_os = "linux")]
fn linux_library(name: &str) -> bool {
    ["/usr/lib", "/usr/lib64", "/usr/local/lib", "/usr/local/lib64", "/usr/lib/x86_64-linux-gnu", "/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/lib/aarch64-linux-gnu"]
        .iter()
        .any(|dir| Path::new(dir).join(name).exists())
}

/// What the build and the game need from the system's packages, with the commands that install
/// them, run (with sudo) on the player's yes. Without them the build goes on, and stops if they
/// are needed.
#[cfg(target_os = "linux")]
fn plan_packages(ask: &Ask) -> Option<Install> {
    let udev = || command("pkg-config").args(["--exists", "libudev"]).status().is_ok_and(|s| s.success());
    let checks: [(&str, bool); 5] = [
        ("a C compiler", on_path("cc").is_some()),
        ("pkg-config", on_path("pkg-config").is_some()),
        ("libudev's development files", on_path("pkg-config").is_some() && udev()),
        ("the Vulkan loader", linux_library("libvulkan.so.1")),
        ("SDL 3", linux_library("libSDL3.so.0")),
    ];
    let missing: Vec<&str> = checks.iter().filter(|(_, there)| !there).map(|(what, _)| *what).collect();
    if missing.is_empty() {
        println!("System packages: found.");
        return None;
    }
    println!("Not found: {}.", missing.join(", "));
    let (program, commands): (&'static str, [&'static [&'static str]; 2]) = if on_path("apt-get").is_some() {
        ("apt-get", [&["install", "-y", "build-essential", "pkg-config", "libudev-dev", "libvulkan1", "mesa-vulkan-drivers"], &["install", "-y", "libsdl3-0"]])
    } else if on_path("dnf").is_some() {
        ("dnf", [&["install", "-y", "gcc", "pkgconf-pkg-config", "systemd-devel", "vulkan-loader", "mesa-vulkan-drivers"], &["install", "-y", "SDL3"]])
    } else if on_path("pacman").is_some() {
        ("pacman", [&["-S", "--needed", "--noconfirm", "base-devel", "systemd-libs", "vulkan-icd-loader"], &["-S", "--needed", "--noconfirm", "sdl3"]])
    } else {
        say("Install them with your system's packages (README.md, \"Building on Linux\", lists them). The build goes on, and stops if they are needed.");
        return None;
    };
    println!("They come with:");
    for args in commands {
        println!("  sudo {program} {}", args.join(" "));
    }
    if !ask.install("Run those now? (your password is asked for when the work starts)") {
        say("The build goes on without them, and stops if they are needed.");
        return None;
    }
    Some(Install::Packages { program, commands })
}

/// Apple's command line tools and Homebrew's Vulkan loader, MoltenVK and SDL 3.
#[cfg(target_os = "macos")]
fn plan_mac(ask: &Ask) -> AnyResult<Vec<Install>> {
    let tools = command("xcode-select").arg("-p").output().is_ok_and(|out| out.status.success());
    if !tools {
        say("Apple's command line tools (the compiler and the linker) are needed. macOS installs them in a window of its own; setup then stops, to be run again once they are in.");
        if !ask.install("Install them now?") {
            return Err("Apple's command line tools are needed: run `xcode-select --install` in Terminal, then run setup again".into());
        }
        return Ok(vec![Install::AppleTools]);
    }
    let Some(brew) = homebrew() else {
        say("Homebrew is needed for the Vulkan loader, MoltenVK and SDL 3. Install it as https://brew.sh says, then run setup again.");
        return Err("install Homebrew (https://brew.sh), then run setup again".into());
    };
    let missing = missing_brew(&brew);
    if missing.is_empty() {
        println!("Homebrew's packages: found.");
        return Ok(Vec::new());
    }
    let names = missing.join(" ");
    if !ask.install(&format!("FaceShip Archipelago needs Homebrew's {}. Install them now (brew install {names})?", missing.join(", "))) {
        return Err(format!("run `brew install {names}` in Terminal, then run setup again").into());
    }
    Ok(vec![Install::Brew { brew, names: missing }])
}

#[cfg(target_os = "macos")]
fn homebrew() -> Option<PathBuf> {
    on_path("brew").or_else(|| ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"].iter().map(PathBuf::from).find(|p| p.is_file()))
}

/// Homebrew's packages the game needs that are not installed.
#[cfg(target_os = "macos")]
fn missing_brew(brew: &Path) -> Vec<&'static str> {
    let prefix = command(brew)
        .arg("--prefix")
        .output()
        .ok()
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("/opt/homebrew"));
    let packages = [("vulkan-loader", "libvulkan.1.dylib"), ("molten-vk", "libMoltenVK.dylib"), ("sdl3", "libSDL3.dylib")];
    packages.iter().filter(|(_, lib)| !prefix.join("lib").join(lib).exists()).map(|(name, _)| *name).collect()
}

/// What the game cannot start without that is still missing, said as what to do; `None` when
/// nothing is.
pub(crate) fn missing_to_play(root: &Path) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let beside = root.join("game").join("target").join("release").join("libSDL3.so.0");
        if !linux_library("libSDL3.so.0") && !beside.exists() {
            return Some("the game needs SDL 3.2 or newer, which is not installed. Install it (README.md, \"Building on Linux\"), then start the launcher.".into());
        }
        if !linux_library("libvulkan.so.1") {
            return Some("the Vulkan loader (libvulkan.so.1) is not installed. Install it with your system's packages, then start the launcher.".into());
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(brew) = homebrew() {
        let missing = missing_brew(&brew);
        if !missing.is_empty() {
            return Some(format!("Homebrew's {} is not installed: run `brew install {}`, then start the launcher.", missing.join(" and "), missing.join(" ")));
        }
    }
    let _ = root;
    None
}

// ---------------------------------------------------------------------------------------------
// The source
// ---------------------------------------------------------------------------------------------

/// Whether `rel` stays inside the folder it is joined to.
fn inside(rel: &Path) -> bool {
    rel.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Whether a folder on the way from `root` to `path` is a link (a symlink or a junction), which a
/// removal would follow out of Starship's folder.
fn through_link(root: &Path, path: &Path) -> bool {
    path.ancestors().skip(1).take_while(|dir| *dir != root).any(|dir| std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()))
        || std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// The key a name is compared by where the drive tells no capitals apart (Windows, macOS): a file
/// renamed only in its capitals is the same file there, not one to remove.
fn same_name(name: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) { name.to_lowercase() } else { name.to_string() }
}

/// Removes `dir` if nothing but a file manager's litter is left in it.
fn remove_if_empty(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    let names: Vec<_> = entries.flatten().map(|entry| entry.file_name()).collect();
    if !names.iter().all(|name| LITTER.iter().any(|litter| name.as_os_str() == *litter)) {
        return false;
    }
    for name in &names {
        let _ = std::fs::remove_file(dir.join(name));
    }
    std::fs::remove_dir(dir).is_ok()
}

/// Writes the source this program carries into `root`: files that are the same already are left
/// as they are (so that cargo does not build them again), and the files the last setup wrote that
/// this release no longer has are removed, with folders that are left empty. The list of what it
/// writes goes first (with the old one's), so that an unpacking stopped half way leaves a folder
/// the next setup knows as its own.
fn unpack_source(root: &Path) -> AnyResult<()> {
    let Some(source) = SOURCE else { return Ok(()) };
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(source))?;
    std::fs::create_dir_all(root)?;
    let manifest = root.join(MANIFEST);
    let old: BTreeSet<String> = std::fs::read_to_string(&manifest).map(|text| text.lines().map(str::to_string).collect()).unwrap_or_default();
    let mut new = BTreeSet::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if let Some(rel) = entry.enclosed_name().filter(|_| !entry.is_dir()) {
            new.insert(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    let write_list = |names: &BTreeSet<String>| -> std::io::Result<()> {
        let list: Vec<&str> = names.iter().map(String::as_str).collect();
        std::fs::write(&manifest, list.join("\n") + "\n")
    };
    write_list(&old.union(&new).cloned().collect())?;
    let (mut written, mut same) = (0, 0);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(rel) = entry.enclosed_name() else { continue };
        let path = root.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut data)?;
        if std::fs::read(&path).is_ok_and(|have| have == data) {
            same += 1;
        } else {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, &data).map_err(|e| sb4_kits::net::file_error(&path, &e))?;
            written += 1;
        }
    }
    let kept: BTreeSet<String> = new.iter().map(|name| same_name(name)).collect();
    let mut removed = 0;
    for gone in old.difference(&new) {
        let rel = Path::new(gone);
        if !inside(rel) || kept.contains(&same_name(gone)) {
            continue;
        }
        let path = root.join(rel);
        if through_link(root, &path) {
            continue;
        }
        if path.is_file() && std::fs::remove_file(&path).is_ok() {
            removed += 1;
            // Folders left empty: an empty crate folder would stop the workspace from loading.
            for dir in path.ancestors().skip(1).take_while(|dir| *dir != root) {
                if !remove_if_empty(dir) {
                    break;
                }
            }
        }
    }
    write_list(&new)?;
    println!("Written: {written} files ({same} were the same already{}).", if removed > 0 { format!(", {removed} old ones removed") } else { String::new() });
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// At the end
// ---------------------------------------------------------------------------------------------

/// Starship's launcher on the desktop and in the Start menu, as shortcuts made by Windows' own
/// scripting (the paths go in as variables, so that no name needs quoting).
#[cfg(windows)]
fn add_shortcuts(root: &Path) {
    let launcher = root.join("target").join("release").join("sb4-launcher.exe");
    if !launcher.is_file() {
        return;
    }
    // A shortcut named FaceShip Archipelago Launcher that starts another copy (one put there by hand, say) is left as
    // it is.
    let script = "$shell = New-Object -ComObject WScript.Shell; \
        foreach ($dir in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))) { \
        $path = Join-Path $dir 'FaceShip Archipelago Launcher.lnk'; \
        if ((Test-Path -LiteralPath $path) -and ($shell.CreateShortcut($path).TargetPath -ne $env:SB4_LAUNCHER)) { Write-Output \"kept $path\"; continue } \
        $link = $shell.CreateShortcut($path); \
        $link.TargetPath = $env:SB4_LAUNCHER; $link.WorkingDirectory = $env:SB4_ROOT; \
        $link.IconLocation = $env:SB4_LAUNCHER + ',0'; $link.Description = 'FaceShip Archipelago Launcher'; $link.Save(); \
        Write-Output \"made $path\" }";
    let output = command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("SB4_LAUNCHER", &launcher)
        .env("SB4_ROOT", root)
        .stdin(Stdio::null())
        .output();
    match output {
        Ok(out) if out.status.success() => {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(path) = line.strip_prefix("made ") {
                    println!("Shortcut: {path}");
                } else if let Some(path) = line.strip_prefix("kept ") {
                    println!("note: {path} starts another copy of FaceShip Archipelago, so it was left as it is");
                }
            }
        }
        _ => println!("note: the shortcuts could not be made; start the launcher from {}", launcher.display()),
    }
}

#[cfg(not(windows))]
fn add_shortcuts(_root: &Path) {}

/// Starts the launcher on its own, so that it stays when this program's window closes.
pub(crate) fn start_launcher(launcher: &Path, root: &Path) -> std::io::Result<()> {
    // An app is started as the Finder starts one.
    let mut command = if launcher.extension().is_some_and(|e| e == "app") {
        let mut open = Command::new("open");
        open.arg(launcher);
        open
    } else {
        Command::new(launcher)
    };
    command.current_dir(root).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    command.spawn().map(drop)
}

/// Where a Linux desktop started this program with no terminal (a double-click in a file
/// manager): opens it again in one, so that it can ask its questions. False when none is found.
/// The copy it opens has a terminal, so it never opens another.
#[cfg(target_os = "linux")]
pub fn reopen_in_terminal() -> bool {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let terminals: [(&str, &[&str]); 9] = [
        ("x-terminal-emulator", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("kgx", &["--"]),
        ("konsole", &["-e"]),
        ("xfce4-terminal", &["-x"]),
        ("alacritty", &["-e"]),
        ("kitty", &[]),
        ("foot", &[]),
        ("xterm", &["-e"]),
    ];
    terminals.iter().any(|(terminal, args)| on_path(terminal).is_some() && Command::new(terminal).args(*args).arg(&exe).spawn().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragged_paths_lose_their_quotes_and_escapes() {
        assert_eq!(unquote("  \"C:\\Games\\My Disc.wbfs\" "), "C:\\Games\\My Disc.wbfs");
        assert_eq!(unquote("& 'C:\\Games\\My Disc.rvz'"), "C:\\Games\\My Disc.rvz");
        assert_eq!(unquote("'/home/a/My Disc.iso'"), "/home/a/My Disc.iso");
        if cfg!(windows) {
            assert_eq!(unquote("C:\\Games\\disc.iso"), "C:\\Games\\disc.iso");
        } else {
            assert_eq!(unquote("/Users/a/My\\ Disc\\ \\(USA\\).rvz "), "/Users/a/My Disc (USA).rvz");
        }
    }

    #[test]
    fn a_sha256_file_gives_its_first_word() {
        let hash = "a".repeat(64);
        assert_eq!(sha256_in(&format!("{hash} *rustup-init.exe\n")), Some(hash.clone()));
        assert_eq!(sha256_in(&format!("{}  ./rustup-init", hash.to_ascii_uppercase())), Some(hash));
        assert_eq!(sha256_in("<html>Not Found</html>"), None);
        assert_eq!(sha256_in(""), None);
    }

    #[test]
    fn rust_versions_are_read_and_compared() {
        assert_eq!(rust_version("rustc 1.100.1 (3acc79c0c 2026-11-05)"), Some((1, 100)));
        assert_eq!(rust_version("rustc 1.75.0"), Some((1, 75)));
        assert_eq!(rust_version("rustc 1.95.0-nightly (abc 2026-01-01)"), Some((1, 95)));
        assert_eq!(rust_version(""), None);
        assert!((1, 75) < OLDEST_RUST && (1, 100) >= OLDEST_RUST && (2, 0) >= OLDEST_RUST);
    }

    #[test]
    fn every_system_built_for_has_a_rust_installer() {
        assert!(rustup_target().is_some());
    }

    #[test]
    fn removed_files_stay_inside_the_folder() {
        assert!(inside(Path::new("crates/old/src/lib.rs")));
        assert!(!inside(Path::new("../outside.txt")));
        assert!(!inside(Path::new("/etc/passwd")));
        assert!(!inside(Path::new("crates/../../x")));
    }

    #[test]
    fn a_folder_with_litter_only_is_removed() {
        let dir = std::env::temp_dir().join(format!("sb4-setup-litter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".DS_Store"), b"x").unwrap();
        std::fs::write(dir.join("Thumbs.db"), b"x").unwrap();
        assert!(remove_if_empty(&dir) && !dir.exists());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), b"mine").unwrap();
        assert!(!remove_if_empty(&dir) && dir.join("notes.txt").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_that_is_not_the_game_is_told_apart() {
        let dir = std::env::temp_dir().join(format!("sb4-setup-test-{}", std::process::id()));
        let sys = dir.join("game").join("sys");
        std::fs::create_dir_all(&sys).unwrap();
        assert!(identify(&dir.join("game")).unwrap_err().contains("no sys/main.dol"));
        std::fs::write(sys.join("main.dol"), b"").unwrap();
        std::fs::write(sys.join("boot.bin"), b"RMGE01").unwrap();
        assert!(identify(&dir.join("game")).unwrap_err().contains("SB4E01"));
        std::fs::write(sys.join("boot.bin"), b"SB4E01").unwrap();
        assert_eq!(identify(&dir.join("game")), Ok(Game::Folder(dir.join("game"))));
        assert!(identify(&dir.join("missing.iso")).unwrap_err().contains("not found"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
