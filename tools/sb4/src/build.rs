//! `sb4 build`: everything, in order, from the player's extracted game files.
//!
//! What it builds is the player's choice (the HD texture pack, and each upscaler kit: see
//! `sb4_hd::choices`), given on the command line, asked once on a terminal, and kept in the
//! checkout for the next build and for the launcher's updates. The slow parts that do not
//! depend on each other run together: the launcher and the game compile side by side while the
//! kits download, and the second builds (each with its icon) go side by side too.

use crate::{AnyResult, check_game_folder, dol_file, load_dol, recompile, sdl};
use sb4_hd::choices::{Choices, DLSS_NOTICE, HD_TIME, HD_TIME_SHORT, Part, Wanted};
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What the player gave on the command line for this build.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The model the HD pack is made with, over the default.
    pub model: Option<String>,
    /// The choices given as `--hd`, `--no-dlss` and the like.
    pub given: Choices,
    /// `--no-kits`: no kit this time, whatever was chosen (nothing is kept of it).
    pub no_kits: bool,
    /// `--sequential`: one program at a time.
    pub sequential: bool,
    /// `--dry-run`: say what would be built, and build nothing.
    pub dry_run: bool,
    /// `--no-desktop` (Linux): no entries in the desktop's app menu.
    pub no_desktop: bool,
}

/// What `sb4 build` says of the HD texture pack when it could not be made.
pub const HD_NOT_MADE: &str = "the one from before, if there is one, stays in use; run `sb4 hd-pack` to try again";

/// The note printed where the pack step failed and the build goes on.
pub fn hd_note(error: &dyn Error) -> String {
    format!("note: {error}; {HD_NOT_MADE}")
}

/// A program to start, as every program this tool starts is made: where this process has no
/// console (the setup program's window, on Windows), the program gets none either, so that no
/// console window opens for it; what it prints still comes where this process's output goes.
pub fn command(program: impl AsRef<OsStr>) -> std::process::Command {
    #[allow(unused_mut)] // set only on Windows
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The processes on this process's console: none when it has no console at all (a
        // windowed program), which is not the same as a console with no window (a hidden one).
        let mut first = 0u32;
        // SAFETY: room for one process id is given, and its size.
        let attached = unsafe { windows_sys::Win32::System::Console::GetConsoleProcessList(&mut first, 1) };
        if attached == 0 {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
    }
    command
}

/// Runs a program in `dir`, with its output going where this program's does, failing with
/// `what` if it does not succeed.
pub fn run_step(what: &str, dir: &Path, program: &str, args: &[&OsStr]) -> AnyResult<()> {
    let mut command = command(program);
    command.args(args).current_dir(dir);
    for (name, value) in child_env(dir, program) {
        command.env(name, value);
    }
    let status = command.status().map_err(|e| format!("{what}: could not start {program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{what} failed ({status})").into()) }
}

/// What a build's programs are started with beyond what they inherit: the short build folder
/// for a checkout in a deep folder, and cargo's own folder on the path where cargo is not
/// found on it.
fn child_env(dir: &Path, program: &str) -> Vec<(OsString, OsString)> {
    let mut env = Vec::new();
    if program == "cargo" {
        if long_checkout(dir) && std::env::var_os("CARGO_BUILD_BUILD_DIR").is_none() {
            // Cargo's own files for a crate sit about 120 characters below the build folder, and
            // the linker cannot open paths past Windows' 260: from a deep checkout they go to a
            // short folder of each workspace's own, under Cargo's home. The programs stay in
            // `target`.
            env.push(("CARGO_BUILD_BUILD_DIR".into(), "{cargo-cache-home}/build/{workspace-path-hash}".into()));
        }
        if let Some(path) = path_with_cargo() {
            env.push(("PATH".into(), path));
        }
    }
    env
}

/// The path with cargo's own folder (`~/.cargo/bin`) added, when cargo is not found on the path
/// as it is but is there: a terminal opened before Rust was installed has no such entry.
fn path_with_cargo() -> Option<OsString> {
    if find_on_path("cargo", std::env::var_os("PATH").as_deref()).is_some() {
        return None;
    }
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?).join(".cargo")))?;
    let bin = home.join("bin");
    find_on_path("cargo", Some(bin.as_os_str()))?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&path))).ok()
}

/// Whether cargo is there to build with: on the path, or in its own folder (`~/.cargo/bin`).
pub(crate) fn cargo_found() -> bool {
    find_on_path("cargo", std::env::var_os("PATH").as_deref()).is_some() || path_with_cargo().is_some()
}

/// The program `name` in one of the folders of `path`.
pub(crate) fn find_on_path(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(path?).map(|dir| dir.join(&file)).find(|candidate| candidate.is_file())
}

/// A checkout deep enough that Cargo's files in its `target` folder (and in
/// `tools/hd-pack/target`) would pass Windows' 260-character path limit.
pub fn long_checkout(dir: &Path) -> bool {
    cfg!(windows) && std::path::absolute(dir).map_or(dir.as_os_str().len(), |p| p.as_os_str().len()) > 110
}

// ---------------------------------------------------------------------------------------------
// Running programs together
// ---------------------------------------------------------------------------------------------

/// Whether programs may run at the same time here: with the cores for it (the launcher's and
/// the game's compilers each want several) and not told otherwise.
fn may_run_together(options: &Options) -> bool {
    !options.sequential && std::env::var_os("SB4_BUILD_SEQUENTIAL").is_none() && std::thread::available_parallelism().map_or(1, |n| n.get()) >= 6
}

/// The cores a build uses.
fn cores() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// The memory, in gigabytes, one compiler of the game takes at its most: 0.85 GB was the largest
/// seen (and 0.3 on average) over a clean build (see PLAN.md, "Build choices and build speed"), and the rest is
/// room. A PC with many cores and little memory would otherwise fill it with as many compilers as
/// it has cores, and then crawl or fail.
const GAME_GB_PER_JOB: f64 = 1.0;

/// The memory free now, in gigabytes; none where it cannot be told.
pub fn free_memory_gb() -> Option<f64> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        // SAFETY: `status` is a valid, initialised structure with its length set, as the call needs.
        let status = unsafe {
            let mut status: MEMORYSTATUSEX = std::mem::zeroed();
            status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            (GlobalMemoryStatusEx(&mut status) != 0).then_some(status)
        }?;
        Some(status.ullAvailPhys as f64 / 1e9)
    }
    #[cfg(not(windows))]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
        Some(line.split_whitespace().nth(1)?.parse::<f64>().ok()? / 1e6)
    }
}

/// How many compilers of the game to run: as many as there are cores, unless the memory
/// free would not hold them (at least two, and never more than the cores). A job count the
/// player set in `CARGO_BUILD_JOBS` is theirs.
pub fn game_jobs(cores: usize, free_gb: Option<f64>) -> usize {
    match free_gb {
        Some(gb) => ((gb / GAME_GB_PER_JOB) as usize).clamp(2, cores.max(2)),
        None => cores,
    }
}

/// The environment that limits the jobs of a cargo that builds the game, where memory is short.
fn game_jobs_env(cores: usize) -> Vec<(&'static str, String)> {
    if std::env::var_os("CARGO_BUILD_JOBS").is_some() {
        return Vec::new();
    }
    let jobs = game_jobs(cores, free_memory_gb());
    if jobs < cores {
        println!("note: {:.0} GB of memory is free, so the game is compiled {jobs} at a time instead of {cores}", free_memory_gb().unwrap_or(0.0));
        vec![("CARGO_BUILD_JOBS", jobs.to_string())]
    } else {
        Vec::new()
    }
}

/// The lines a program printed last, kept to tell why it failed.
#[derive(Default)]
struct Tail(Vec<String>);

impl Tail {
    fn push(&mut self, line: String) {
        if self.0.len() >= 60 {
            self.0.remove(0);
        }
        self.0.push(line);
    }

    fn text(&self) -> String {
        self.0.join("\n")
    }
}

/// Runs a program as `run_step` does, but with its output taken in line by line and printed
/// with `tag` before each, so that programs run together stay readable; on failure the words
/// of the build's own say what to do about it.
fn run_tagged(tag: &str, what: &str, dir: &Path, program: &str, args: &[OsString], extra_env: &[(&str, String)]) -> Result<(), String> {
    use std::process::Stdio;
    let mut command = command(program);
    command.args(args).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (name, value) in child_env(dir, program) {
        command.env(name, value);
    }
    // Two programs drawing a progress bar each would write over one another.
    command.env("CARGO_TERM_PROGRESS_WHEN", "never");
    for (name, value) in extra_env {
        command.env(name, value);
    }
    let mut child = command.spawn().map_err(|e| format!("{what}: could not start {program}: {e}"))?;
    let tail = std::sync::Mutex::new(Tail::default());
    std::thread::scope(|scope| {
        let relay = |stream: Box<dyn std::io::Read + Send>| {
            let tail = &tail;
            scope.spawn(move || {
                for line in std::io::BufReader::new(stream).lines().map_while(Result::ok) {
                    println!("[{tag}] {line}");
                    tail.lock().unwrap().push(line);
                }
            });
        };
        relay(Box::new(child.stdout.take().expect("piped")));
        relay(Box::new(child.stderr.take().expect("piped")));
    });
    let status = child.wait().map_err(|e| format!("{what}: {e}"))?;
    if status.success() {
        return Ok(());
    }
    let tail = tail.into_inner().unwrap().text();
    let hint = explain_failure(&tail).map(|hint| format!(". {hint}")).unwrap_or_default();
    Err(format!("{what} failed ({status}){hint}"))
}

/// What to do about a build that failed, from the last of what it printed: the usual reasons a
/// build fails on a player's PC, which is not the code's fault. None for any other.
pub fn explain_failure(output: &str) -> Option<&'static str> {
    let has = |needles: &[&str]| needles.iter().any(|n| output.contains(n));
    if has(&["No space left", "not enough space", "os error 112", "There is not enough space on the disk"]) {
        Some("The drive is full: free some space on it (a clean build needs about 4 GB, more with the HD texture pack) and run `sb4 build` again")
    } else if has(&["Access is denied", "os error 5)", "os error 32", "being used by another process"]) {
        Some("A program of this checkout is still running, so its file cannot be replaced: close the launcher and the game, then run `sb4 build` again")
    } else if has(&["LNK1104", "path too long", "os error 206", "filename or extension is too long"]) {
        Some("Windows could not open a file: either a program of this checkout is still running (close the launcher and the game), or the checkout's folder is too deep (paths pass 260 characters): move it to a short one such as C:\\Starship")
    } else if has(&["link.exe` not found", "linker `link.exe`", "LNK1181"]) {
        Some("The C++ build tools are missing: install the Visual Studio Build Tools with its \"Desktop development with C++\" part, then run `sb4 build` again")
    } else if has(&["failed to download", "failed to get", "Could not resolve host", "unable to update registry", "spurious network error", "failed to fetch"]) {
        Some("Cargo could not get its crates: check the network connection, then run `sb4 build` again (what was downloaded is kept)")
    } else {
        None
    }
}

// ---------------------------------------------------------------------------------------------
// Questions
// ---------------------------------------------------------------------------------------------

/// What the player is told of one part before choosing it.
pub fn describe(part: Part) -> String {
    match part {
        Part::Hd => format!("HD texture pack: every texture upscaled four times in each direction; {HD_TIME}."),
        Part::Dlss => {
            let size = sb4_kits::find("dlss").map(|k| k.download_words()).unwrap_or_default();
            format!("NVIDIA DLSS ({size} to download): DLSS upscaling with Ray Reconstruction (the path tracer's denoiser), frame generation and Reflex, from NVIDIA's Streamline kit, for GeForce RTX cards only. {DLSS_NOTICE}")
        }
        Part::Fsr => {
            let size = sb4_kits::find("fsr").map(|k| k.download_words()).unwrap_or_default();
            format!("AMD FSR ({size} to download): FSR 3.1 upscaling and FSR 3 frame generation, which run on any graphics card.")
        }
        Part::Xess => {
            let size = sb4_kits::find("xess").map(|k| k.download_words()).unwrap_or_default();
            format!("Intel XeSS ({size} to download): XeSS upscaling, which runs on any graphics card.")
        }
    }
}

/// `text` broken into lines of at most `width` characters, at the spaces.
pub fn wrap(text: &str, width: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines.join("\n")
}

/// Asks about each part in `parts` that is not decided, taking the answers from `input`: yes or
/// no, or nothing for the default (`defaults`). A line that is neither is asked again, and the
/// end of the input answers with the default.
pub fn ask(parts: &[Part], defaults: &Wanted, input: &mut dyn BufRead, out: &mut dyn Write) -> Vec<(Part, bool)> {
    let mut answers = Vec::new();
    if parts.is_empty() {
        return answers;
    }
    let _ = writeln!(out, "\nWhat should be built and fetched? Each can be added later with `sb4 build --{}` and the like, and your answers are kept in hd/choices.txt.", parts[0].id());
    for &part in parts {
        let default = defaults.get(part);
        let _ = writeln!(out, "\n{}", wrap(&describe(part), 78));
        let answer = loop {
            let _ = write!(out, "{}? {} ", if part == Part::Hd { "Build it now" } else { "Fetch it" }, if default { "[Y/n]" } else { "[y/N]" });
            let _ = out.flush();
            let mut line = String::new();
            match input.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = writeln!(out);
                    break default;
                }
                Ok(_) => match line.trim().to_ascii_lowercase().as_str() {
                    "" => break default,
                    "y" | "yes" => break true,
                    "n" | "no" => break false,
                    _ => {
                        let _ = writeln!(out, "Please answer y or n.");
                    }
                },
            }
        };
        answers.push((part, answer));
    }
    answers
}

/// Whether the build may ask: only where a person is typing at it.
pub(crate) fn on_a_terminal() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

/// The choices for this build: what is kept, over which the command line has its say, and for
/// the parts still undecided the answers of a person at a terminal (kept too) or else the
/// defaults. Returns what is kept (to write) and what the build does about each part.
pub fn settle(root: &Path, options: &Options, can_ask: bool, input: &mut dyn BufRead, out: &mut dyn Write, nvidia: &dyn Fn() -> bool) -> (Choices, Wanted, bool) {
    let mut choices = Choices::read(root);
    let mut changed = false;
    for part in Part::ALL {
        if let Some(on) = options.given.get(part) {
            changed |= choices.get(part) != Some(on);
            choices.set(part, on);
        }
    }
    let mut undecided = choices.undecided();
    if !KITS {
        undecided.retain(|part| !part.is_kit());
    }
    // What a part is where nobody says: DLSS only where there is an NVIDIA card (asked once, and
    // only when DLSS is left to the default).
    let card = choices.dlss.is_none() && nvidia();
    let defaults = choices.wanted(root, card);
    if can_ask && !undecided.is_empty() {
        for (part, on) in ask(&undecided, &defaults, input, out) {
            choices.set(part, on);
            changed = true;
        }
    }
    let mut wanted = choices.wanted(root, card);
    if options.no_kits || !KITS {
        wanted.fsr = false;
        wanted.xess = false;
        wanted.dlss = false;
    }
    (choices, wanted, changed)
}

// ---------------------------------------------------------------------------------------------
// Checks before the long work starts
// ---------------------------------------------------------------------------------------------

/// What a clean build of the launcher, the game and the tools takes on the drive (measured: 2.4 GB
/// for the launcher's and the tools' folder, 0.8 GB for the game's, 0.1 GB for its code), with a
/// margin.
const CLEAN_BUILD_GB: f64 = 3.7;
/// What a build needs on top of the programs already built (their changed parts, the copies kept
/// while they are replaced), with a margin: a second build or an update is not refused for
/// room that a clean build would need.
const REBUILD_GB: f64 = 1.0;
/// What each kit adds when it is not fetched yet: the two kits of FSR and XeSS together came to
/// 0.15 GB; DLSS is a 276 MB download that is kept beside its unpacked files.
const FSR_GB: f64 = 0.1;
const XESS_GB: f64 = 0.1;
const DLSS_GB: f64 = 0.8;
/// What the HD texture pack adds (the pack, its copy while it is replaced, and the models).
const PACK_GB: f64 = 4.0;

/// What the drive must have free for this build: only what is not on it yet, so that a build that
/// changes little is not refused for room that it does not use.
pub fn needed_gb(root: &Path, wanted: &Wanted) -> f64 {
    let suffix = std::env::consts::EXE_SUFFIX;
    let built = root.join("target").join("release").join(format!("sb4-launcher{suffix}")).is_file()
        && root.join("game").join("target").join("release").join(format!("sb4-game{suffix}")).is_file();
    let kits = root.join("hd").join("kits");
    let missing = |wanted: bool, id: &str, gb: f64| if wanted && !kits.join(id).is_dir() { gb } else { 0.0 };
    let pack = if wanted.hd && !root.join("hd").join("pack").is_dir() { PACK_GB } else { 0.0 };
    (if built { REBUILD_GB } else { CLEAN_BUILD_GB })
        + missing(wanted.fsr, "fsr", FSR_GB)
        + missing(wanted.xess, "xess", XESS_GB)
        + missing(wanted.dlss, "dlss", DLSS_GB)
        + pack
}

/// The longest path of a file in the checkout's own folders, with the checkout's path in front:
/// what Windows has to open.
pub fn longest_path(root: &Path) -> usize {
    fn walk(dir: &Path, base: usize, longest: &mut usize, depth: usize) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let path = entry.path();
            // Build output and the player's own game files are not the source's.
            if depth == 0 && ["target", "hd", "extracted", "sdl", ".git", "nand"].iter().any(|skip| name == *skip) {
                continue;
            }
            if name == "target" {
                continue;
            }
            if path.is_dir() {
                if depth < 12 {
                    walk(&path, base, longest, depth + 1);
                }
            } else {
                *longest = (*longest).max(path.as_os_str().len() - base);
            }
        }
    }
    let base = root.as_os_str().len();
    let mut longest = 0;
    walk(root, base, &mut longest, 0);
    base + longest
}

/// The checks that save a player a long wait for an error that does not say what to do: cargo,
/// the game's files, room on the drive, the folder's depth, and programs of the checkout that
/// are still running. Fails with what to do; says what to be careful about otherwise.
pub fn preflight(root: &Path, game: &Path, wanted: &Wanted) -> AnyResult<()> {
    let cargo = command("cargo").arg("--version").envs(child_env(root, "cargo")).output();
    if !cargo.is_ok_and(|out| out.status.success()) {
        return Err("cargo was not found. Install Rust from https://rustup.rs (the default choices are right), open a new terminal so that it is on the path, and run `sb4 build` again".into());
    }
    if !game.is_dir() {
        return Err(format!(
            "there is no game folder at {}. Extract your game first (the launcher's Game Files screen does it, or `sb4 extract <disc image>`), then run `sb4 build <folder>`; the folder holds `sys` and `files`",
            game.display()
        )
        .into());
    }
    check_game_folder(game)?;
    if let Err(e) = load_dol(game) {
        return Err(format!("{e}: the folder must be your extracted game (it holds `sys/main.dol`); extract the disc again with `sb4 extract <disc image>` or the launcher's Game Files screen").into());
    }
    let longest = longest_path(root);
    if longest > 255 {
        return Err(format!(
            "this folder is too deep for Windows: its longest file path would be {longest} characters, and Windows opens at most 260. Move the checkout to a short folder such as C:\\Starship and run `sb4 build` there"
        )
        .into());
    }
    let needed = needed_gb(root, wanted);
    if let Some(free) = free_space_gb(root).filter(|free| *free < needed) {
        return Err(format!(
            "there is not enough room on the drive: {free:.1} GB free, and this build needs about {needed:.1} GB{}. Free some space, or put the checkout on another drive, and run `sb4 build` again",
            if wanted.hd { " (turn the HD texture pack off with --no-hd to save about 4)" } else { "" }
        )
        .into());
    }
    let running = running_programs(root);
    if !running.is_empty() {
        let names: Vec<String> = running.iter().filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
        return Err(format!("{} of this checkout is running, and a running program's file cannot be replaced. Close the launcher and the game, then run `sb4 build` again", names.join(" and ")).into());
    }
    Ok(())
}

/// The programs of this checkout that a build would replace and that cannot be written to, which
/// is so while they run (the launcher's updater moves them aside first, and finds none).
pub fn running_programs(root: &Path) -> Vec<PathBuf> {
    let suffix = std::env::consts::EXE_SUFFIX;
    let programs = [root.join("target").join("release").join(format!("sb4-launcher{suffix}")), root.join("game").join("target").join("release").join(format!("sb4-game{suffix}"))];
    programs.into_iter().filter(|p| p.is_file() && std::fs::OpenOptions::new().write(true).open(p).is_err()).collect()
}

/// The free space, in gigabytes, on the drive that holds `dir`; none where it cannot be told.
pub fn free_space_gb(dir: &Path) -> Option<f64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        // The nearest folder that exists: the drive's free space is the same for all of them.
        let existing = std::path::absolute(dir).ok()?.ancestors().find(|d| d.is_dir())?.to_path_buf();
        let wide: Vec<u16> = existing.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0u64;
        // SAFETY: `wide` is a null-terminated path and `free` a valid place for the answer; the
        // other two answers are not asked for.
        let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(free as f64 / 1e9)
    }
    #[cfg(not(windows))]
    {
        // POSIX `df`: the fourth column of its second line is what is free, in 1024-byte blocks.
        let existing = std::path::absolute(dir).ok()?.ancestors().find(|d| d.is_dir())?.to_path_buf();
        let out = std::process::Command::new("df").arg("-Pk").arg(existing).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let blocks: f64 = text.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
        Some(blocks * 1024.0 / 1e9)
    }
}

// ---------------------------------------------------------------------------------------------
// The build
// ---------------------------------------------------------------------------------------------

/// How many crates the generated code is split into.
const RECOMPILE_PARTS: usize = 96;

/// The file in `game/code` that says what its code was made from.
const CODE_STAMP: &str = "made-from.txt";

/// What the generated code depends on: the game's executable, the recompiler's configuration,
/// this program itself (a newer recompiler makes other code) and the number of parts. None where
/// any of them cannot be read.
pub fn recompile_stamp(dol: &Path, config: &Path, parts: usize) -> Option<String> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(std::fs::read(dol).ok()?);
    hash.update([0]);
    hash.update(std::fs::read(config).unwrap_or_default());
    hash.update([0]);
    hash.update(std::fs::read(std::env::current_exe().ok()?).ok()?);
    hash.update((parts as u64).to_le_bytes());
    Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Whether `code` holds the whole of what the recompiler makes, from the same inputs as `stamp`
/// says: its own note matches, and the first and last crates and the table are there.
pub fn code_is_current(code: &Path, stamp: Option<&str>) -> bool {
    let noted = std::fs::read_to_string(code.join(CODE_STAMP)).ok();
    let whole = ["p000", &format!("p{:03}", RECOMPILE_PARTS - 1), "table"].iter().all(|dir| code.join(dir).join("Cargo.toml").is_file() && code.join(dir).join("src").is_dir());
    whole && stamp.is_some() && noted.as_deref() == stamp
}

/// How long each step took, for the account at the end.
#[derive(Default)]
struct Timings(Vec<(String, Duration)>);

impl Timings {
    fn add(&mut self, what: &str, started: Instant) {
        self.0.push((what.to_string(), started.elapsed()));
    }
}

fn seconds(duration: Duration) -> String {
    let s = duration.as_secs_f64();
    if s >= 120.0 { format!("{} min {:02} s", s as u64 / 60, s as u64 % 60) } else { format!("{s:.0} s") }
}

/// The upscaler kits are Windows programs: elsewhere the game is built without them, and they are
/// neither asked about nor fetched.
pub const KITS: bool = cfg!(windows);

/// The programs have icons from the game's files: on Windows built into each program, on Linux
/// pictures beside them. A Mac's programs have none.
pub const ICONS: bool = !cfg!(target_os = "macos");

/// The icons are built into the programs (Windows resources), which are built again to take
/// them in.
pub const ICONS_BUILT_IN: bool = cfg!(windows);

/// Linux: the game uses the system's SDL 3, which the build looks for, and the launcher is put
/// in the desktop's app menu.
pub const DESKTOP: bool = !cfg!(any(windows, target_os = "macos"));

/// Whether the game takes SDL 3 from a file beside its program: it does on Windows and on macOS.
pub const SDL_BESIDE_GAME: bool = cfg!(any(windows, target_os = "macos"));

/// The file name SDL 3 has beside the game on this system.
pub const SDL_FILE: &str = if cfg!(target_os = "macos") { "libSDL3.dylib" } else { "SDL3.dll" };

/// Whether the build ends by making the app (`target/release/Starship.app`): on macOS it does.
pub const APP_BUNDLE: bool = cfg!(target_os = "macos");

/// The environment variable the launcher sets when it runs from the app, so that a build that
/// cannot make the app fails instead of leaving the old app in place.
#[cfg(target_os = "macos")]
pub const APP_REQUIRED: &str = "SB4_APP_REQUIRED";

/// The number of steps (headings) a build with these choices prints: recompiling, the HD pack,
/// the launcher and the game, the icons (not on macOS) and both again with them (Windows), and
/// SDL beside the game (Windows and macOS) or the desktop's (Linux), and on macOS the app.
pub fn step_count(wanted: &Wanted) -> usize {
    2 + usize::from(wanted.hd) + usize::from(ICONS) + usize::from(ICONS_BUILT_IN) + usize::from(SDL_BESIDE_GAME) + usize::from(DESKTOP) + usize::from(APP_BUNDLE)
}

/// `sb4 hd-pack`: builds the pack builder, then the pack. The builder skips the work when the
/// pack is up to date and resumes where an earlier run stopped.
pub fn hd_pack(root: &Path, game: &Path, model: Option<&str>, limit: Option<&str>) -> AnyResult<()> {
    let manifest = root.join("tools").join("hd-pack").join("Cargo.toml");
    let (pack, models) = (root.join("hd").join("pack"), root.join("hd").join("models"));
    let mut args: Vec<&OsStr> = ["run", "--release", "--quiet", "--manifest-path"].into_iter().map(OsStr::new).collect();
    args.extend([manifest.as_os_str(), OsStr::new("--"), OsStr::new("build"), game.as_os_str()]);
    args.extend([OsStr::new("--pack"), pack.as_os_str(), OsStr::new("--models"), models.as_os_str()]);
    if let Some(model) = model {
        args.extend([OsStr::new("--model"), OsStr::new(model)]);
    }
    if let Some(limit) = limit {
        args.extend([OsStr::new("--limit"), OsStr::new(limit)]);
    }
    run_step("the HD texture pack", root, "cargo", &args)
}

/// The kits that are wanted, as the table has them.
fn wanted_kits(wanted: &Wanted) -> Vec<&'static sb4_kits::Kit> {
    Part::ALL.into_iter().filter(|part| part.is_kit() && wanted.get(*part)).filter_map(|part| sb4_kits::find(part.id())).collect()
}

/// What the plan says, for `--dry-run` and the start of a build.
pub fn plan_lines(wanted: &Wanted, root: &Path, parallel: bool) -> Vec<String> {
    let mut lines = Vec::new();
    let line = |part: Part, on: bool, why: &str| format!("  {:<16} {}{why}", part.title(), if on { "yes" } else { "no" });
    let pack_done = sb4_hd::is_complete(&sb4_hd::pack_dir_in_checkout(root));
    lines.push(line(Part::Hd, wanted.hd, if wanted.hd { "" } else if pack_done { " (the pack already made stays in use)" } else { "" }));
    for part in [Part::Dlss, Part::Fsr, Part::Xess] {
        let fetched = sb4_hd::kit_fetched(&sb4_hd::kits_dir_in_checkout(root), part.id());
        let why = match (wanted.get(part), fetched) {
            _ if !KITS => " (a Windows program)",
            (true, true) => " (already fetched)",
            (false, true) => " (the kit already fetched stays in use)",
            _ => "",
        };
        lines.push(line(part, wanted.get(part), why));
    }
    lines.push(format!("  {:<16} {}", "Run together", if parallel { "yes (the launcher beside the game)" } else { "no" }));
    lines
}

/// The account at the end: what was installed, what was not, and how to add it.
pub fn summary(root: &Path, wanted: &Wanted, hd_failed: bool, kits_failed: &[String], sdl_failed: bool) -> Vec<String> {
    let mut lines = vec!["Installed:".to_string()];
    let exe = |dir: PathBuf, name: &str| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)).is_file();
    lines.push(format!("  launcher           {}", if exe(root.join("target").join("release"), "sb4-launcher") { "yes: target/release/sb4-launcher" } else { "no" }));
    lines.push(format!("  game               {}", if exe(root.join("game").join("target").join("release"), "sb4-game") { "yes: game/target/release/sb4-game" } else { "no" }));
    let pack = sb4_hd::pack_dir_in_checkout(root);
    let hd = match sb4_hd::read_manifest(&pack) {
        Some(m) if hd_failed => format!("an earlier pack ({} textures) stays in use; the new one is not finished: run `sb4 hd-pack` to try again", m.textures),
        Some(m) if wanted.hd => format!("yes ({} textures)", m.textures),
        Some(m) => format!("not updated; the pack made earlier ({} textures) stays in use. Update it with `sb4 build --hd`", m.textures),
        None if hd_failed => "not finished: run `sb4 hd-pack` to try again".to_string(),
        None => format!("no. Add it with `sb4 build --hd` ({HD_TIME_SHORT})"),
    };
    lines.push(format!("  {:<18} {hd}", Part::Hd.title()));
    for part in [Part::Dlss, Part::Fsr, Part::Xess] {
        let kit = sb4_kits::find(part.id());
        let there = sb4_hd::kit_fetched(&sb4_hd::kits_dir_in_checkout(root), part.id());
        let state = if !KITS {
            "no (the kits are Windows programs)".to_string()
        } else if there {
            "yes".to_string()
        } else if kits_failed.iter().any(|id| id == part.id()) {
            format!("not fetched (it could not be): run `sb4 build --{}` to try again", part.id())
        } else {
            format!("no. Add it with `sb4 build --{}` ({} to download)", part.id(), kit.map(|k| k.download_words()).unwrap_or_default())
        };
        lines.push(format!("  {:<18} {state}", part.title()));
    }
    if SDL_BESIDE_GAME {
        let there = root.join("game").join("target").join("release").join(SDL_FILE).is_file();
        let state = match (there, sdl_failed) {
            (true, _) => "yes",
            (false, true) => "no (it could not be fetched): run `sb4 sdl` to try again",
            (false, false) => "no",
        };
        lines.push(format!("  {:<18} {state}", "Gamepad motion"));
    }
    if DESKTOP {
        let state = match crate::desktop::sdl3(&root.join("game").join("target").join("release")) {
            Some(found) => format!("yes: {}", found.display()),
            None => "no: install your system's SDL 3 (3.2 or newer); the game needs it for its window, sound and gamepads".to_string(),
        };
        lines.push(format!("  {:<18} {state}", "SDL 3"));
    }
    #[cfg(target_os = "macos")]
    lines.push(format!("  {:<18} {}", "app", if crate::bundle::app_path(root).is_dir() { "yes: target/release/Starship.app" } else { "no: run `sb4 app`" }));
    lines
}

/// `sb4 build`.
pub fn build(root: &Path, game: &Path, options: &Options) -> AnyResult<()> {
    let started = Instant::now();
    let can_ask = on_a_terminal() && !options.dry_run;
    let (choices, wanted, changed) = settle(root, options, can_ask, &mut std::io::stdin().lock(), &mut std::io::stdout(), &sb4_hd::choices::nvidia_card);
    let together = may_run_together(options);
    println!("Building with:");
    for line in plan_lines(&wanted, root, together) {
        println!("{line}");
    }
    if options.dry_run {
        println!("(a dry run: nothing was built or kept)");
        return Ok(());
    }
    preflight(root, game, &wanted)?;
    // Kept once the build can begin: a build that stops at once (no game files, say) has not
    // used the answers, and asks again.
    if changed {
        if let Err(e) = choices.write(root) {
            println!("note: your choices could not be kept ({}: {e}); the next build asks again", Choices::path(root).display());
        }
    }

    let steps = step_count(&wanted);
    let mut step = 0;
    let mut heading = |what: &str| {
        step += 1;
        println!("\n==> [{step}/{steps}] {what}");
    };
    let mut timings = Timings::default();
    let os = |s: &'static str| -> OsString { s.into() };

    heading("Recompiling the game's code (game/code)");
    let t = Instant::now();
    let (code, config) = (root.join("game").join("code"), root.join("game").join("sb4.cfg"));
    let stamp = recompile_stamp(&dol_file(game)?, &config, RECOMPILE_PARTS);
    if stamp.is_some() && code_is_current(&code, stamp.as_deref()) {
        println!("Up to date: made already from these game files by this sb4 (game/code).");
    } else {
        recompile(&load_dol(game)?, &code, RECOMPILE_PARTS, &config)?;
        if let Some(stamp) = &stamp {
            // Kept for the next build, which skips the whole step when nothing it depends on changed.
            let _ = std::fs::write(code.join(CODE_STAMP), stamp);
        }
    }
    timings.add("recompile", t);

    // The pack is optional: when it cannot be made, the launcher and the game are built all the
    // same. A pack that is not wanted is left as it is: a finished one stays in use, and one
    // begun is gone on with when the player turns the pack on.
    let mut hd_failed = false;
    if wanted.hd {
        heading("HD texture pack (hd/pack)");
        let t = Instant::now();
        if let Err(e) = hd_pack(root, game, options.model.as_deref(), None) {
            println!("{}", hd_note(&*e));
            hd_failed = true;
        }
        timings.add("HD texture pack", t);
    }

    // The launcher is the program that writes both icons, and each program takes its icon in as
    // it is built. So the game is built first without a new icon, beside the launcher's first
    // build (nearly all of its compile time is in this step), and once the icons are written
    // each is built again, which is nothing to do where the icon is the one it had. The upscaler
    // kits are fetched meanwhile too: their makers' programs, never kept in the repository, each
    // optional, so the game is built without one that cannot be fetched.
    heading("Building the launcher and the game (target/release, game/target/release)");
    let t = Instant::now();
    let launcher_args: Vec<OsString> = vec![os("build"), os("--release"), os("-p"), os("sb4-launcher")];
    let game_dir = root.join("game");
    let game_args: Vec<OsString> = vec![os("build"), os("--release")];
    let kits = wanted_kits(&wanted);
    let mut kits_failed: Vec<String> = Vec::new();
    let mut launcher_built: Result<(), String> = Ok(());
    let mut code_built: Result<(), String> = Ok(());
    // The launcher is the smaller job: beside the game it takes a share of the cores, so
    // that the game, which is not, keeps most of them.
    let launcher_env = if together { vec![("CARGO_BUILD_JOBS", (cores() / 4).max(2).to_string())] } else { Vec::new() };
    let game_env = game_jobs_env(cores());
    if together {
        std::thread::scope(|scope| {
            let launcher = scope.spawn(|| run_tagged("launcher", "building the launcher", root, "cargo", &launcher_args, &launcher_env));
            let fetch = (!kits.is_empty()).then(|| scope.spawn(|| fetch_kits(root, &kits)));
            code_built = run_tagged("game", "building the game", &game_dir, "cargo", &game_args, &game_env);
            launcher_built = launcher.join().unwrap_or_else(|_| Err("building the launcher stopped unexpectedly".to_string()));
            if let Some(fetch) = fetch {
                kits_failed = fetch.join().unwrap_or_default();
            }
        });
    } else {
        launcher_built = run_tagged("launcher", "building the launcher", root, "cargo", &launcher_args, &launcher_env);
        if launcher_built.is_ok() {
            code_built = run_tagged("game", "building the game", &game_dir, "cargo", &game_args, &game_env);
        }
        kits_failed = fetch_kits(root, &kits);
    }
    for id in &kits_failed {
        println!("note: the {id} kit could not be fetched; the game is built without it");
    }
    launcher_built?;
    code_built?;
    timings.add("launcher and game", t);

    if ICONS {
        icons(root, game, &mut heading, &mut timings, together, (&launcher_args, &launcher_env), (&game_dir, &game_args, &game_env))?;
    }

    // Optional: a game without SDL 3 beside it reads gamepads as it always has, so a download
    // that fails (no network, say) leaves the build done.
    let mut sdl_failed = false;
    if SDL_BESIDE_GAME {
        // (On macOS the one Homebrew has is copied, whatever its version.)
        let version = if cfg!(windows) { sdl::VERSION } else { "3" };
        heading(&format!("Gamepad motion, touchpad and vibration (SDL {version} beside the game)"));
        let t = Instant::now();
        if let Err(e) = sdl::place(&root.join("sdl"), &crate::sdl_dirs(root)) {
            let release = root.join("game").join("target").join("release").join(SDL_FILE);
            let kept = if release.is_file() {
                "the game keeps the SDL library it has"
            } else {
                "the game reads PlayStation and Switch pads without their motion, touchpad and vibration"
            };
            println!("note: {e}; {kept}");
            sdl_failed = true;
        }
        timings.add("SDL", t);
    }

    if DESKTOP {
        heading("SDL 3 and the desktop's app menu");
        desktop(root, options.no_desktop);
    }

    // The app is made of what is built and what SDL put in place, so that it comes after them. Like
    // SDL it is a part that can fail with the programs themselves built, which are used from
    // target/release as they were.
    #[cfg(target_os = "macos")]
    {
        heading("The app (target/release/Starship.app)");
        let t = Instant::now();
        if let Err(e) = crate::bundle::make(root, game) {
            // An update run from the app itself is told to fail here: it would restart from the
            // old app and say it had updated.
            if std::env::var_os(APP_REQUIRED).is_some() {
                return Err(format!("the app could not be made: {e}").into());
            }
            println!("note: {e}; run `sb4 app` to try again");
        }
        timings.add("app", t);
    }

    println!("\nBuilt in {}.", seconds(started.elapsed()));
    for (what, took) in &timings.0 {
        println!("  {what:<34} {}", seconds(*took));
    }
    println!();
    for line in summary(root, &wanted, hd_failed, &kits_failed, sdl_failed) {
        println!("{line}");
    }
    #[cfg(target_os = "macos")]
    if crate::bundle::app_path(root).is_dir() {
        println!("\nStart the app: open target/release/{}", crate::bundle::APP_NAME);
        return Ok(());
    }
    println!("\nStart the launcher: target/release/sb4-launcher");
    Ok(())
}

/// The cargo command line and environment of a program's build.
type Cargo<'a> = (&'a [OsString], &'a [(&'static str, String)]);

/// The programs' icons, and the game and the launcher built again to take them in.
fn icons(
    root: &Path,
    game: &Path,
    heading: &mut dyn FnMut(&str),
    timings: &mut Timings,
    together: bool,
    (launcher_args, launcher_env): Cargo,
    (game_dir, game_args, game_env): (&Path, &[OsString], &[(&'static str, String)]),
) -> AnyResult<()> {
    // Each program's icon is a picture from the player's game files (its HD copy when the pack
    // is built): the ship for the launcher, the save file's icon for the game. A program whose
    // icon cannot be written is built all the same. On Windows each goes into its program file;
    // on Linux it is a picture beside the program, which the game's window and the desktop's
    // entries show.
    let (game_icon, launcher_icon) = icon_files(root);
    let shown = |icon: &Path| icon.strip_prefix(root).unwrap_or(icon).to_string_lossy().replace('\\', "/");
    heading(&format!("The programs' icons ({}, {})", shown(&launcher_icon), shown(&game_icon)));
    let t = Instant::now();
    let launcher_exe = root.join("target").join("release").join(format!("sb4-launcher{}", std::env::consts::EXE_SUFFIX));
    let write_icon = |flag: &'static str, icon: &Path, program: &str| -> bool {
        // The program as it was built, not through cargo: cargo would build it again first.
        let args = [OsStr::new(flag), game.as_os_str(), icon.as_os_str()];
        let status = command(&launcher_exe).args(args).current_dir(root).status();
        match status {
            Ok(status) if status.success() => true,
            other => {
                let why = match other {
                    Ok(status) => format!("writing the icon failed ({status})"),
                    Err(e) => format!("writing the icon: could not start {}: {e}", launcher_exe.display()),
                };
                let kept = if icon.is_file() { "keeps the icon it had" } else { "gets no program icon" };
                println!("note: {why}; {program} {kept}");
                false
            }
        }
    };
    write_icon("--write-game-icon", &game_icon, "the game");
    let launcher_icon = write_icon("--write-icon", &launcher_icon, "the launcher");
    timings.add("icons", t);
    if !ICONS_BUILT_IN {
        return Ok(());
    }

    // The launcher is built again for its icon (the file is left alone when it holds the same
    // icon, and then there is nothing to build), beside the game's own last build. If it fails (a
    // launcher left open cannot be written over), the game is still built, and the launcher keeps
    // the program file it has.
    heading("Building the game and the launcher again, with their icons");
    let t = Instant::now();
    let mut relaunched: Result<(), String> = Ok(());
    let built: Result<(), String>;
    if together && launcher_icon {
        built = std::thread::scope(|scope| {
            let launcher = scope.spawn(|| run_tagged("launcher", "building the launcher again", root, "cargo", launcher_args, launcher_env));
            let built = run_tagged("game", "building the game", game_dir, "cargo", game_args, game_env);
            relaunched = launcher.join().unwrap_or_else(|_| Err("building the launcher stopped unexpectedly".to_string()));
            built
        });
    } else {
        built = run_tagged("game", "building the game", game_dir, "cargo", game_args, game_env);
        if launcher_icon {
            relaunched = run_tagged("launcher", "building the launcher again", root, "cargo", launcher_args, launcher_env);
        }
    }
    if let Err(e) = relaunched {
        println!("note: {e}; the launcher's program file keeps the icon it had");
    }
    built?;
    timings.add("with their icons", t);
    Ok(())
}

/// Where the game's icon and the launcher's are written: on Windows the files built into the
/// programs, on Linux pictures beside them.
fn icon_files(root: &Path) -> (PathBuf, PathBuf) {
    if ICONS_BUILT_IN {
        (root.join("game").join("app").join("icon.ico"), root.join("launcher").join("icon.ico"))
    } else {
        (root.join("game").join("target").join("release").join("sb4-game.png"), root.join("target").join("release").join("sb4-launcher.png"))
    }
}

/// Linux: says where the game's SDL 3 is (or what to install), and puts the programs' entries in
/// the desktop's app menu (not with `--no-desktop`).
fn desktop(root: &Path, no_desktop: bool) {
    use crate::desktop;
    let (release, game_release) = (root.join("target").join("release"), root.join("game").join("target").join("release"));
    match desktop::sdl3(&game_release) {
        Some(found) => println!("The game's SDL 3: {}", found.display()),
        None => println!(
            "note: SDL 3 (libSDL3.so.0, 3.2 or newer) was not found. The game needs it for its window, sound \
             and gamepads: install your system's SDL 3 (libsdl3-0 on Debian and Ubuntu, SDL3 on Fedora, \
             sdl3 on Arch), or put a libSDL3.so.0 you built beside the game"
        ),
    }
    if no_desktop {
        return;
    }
    let (game_icon, launcher_icon) = icon_files(root);
    let (launcher, game) = (release.join("sb4-launcher"), game_release.join("sb4-game"));
    let entries = [
        desktop::Entry {
            id: "sb4-launcher",
            name: "FaceShip Archipelago Launcher",
            comment: "Settings, game files and Play",
            program: &launcher,
            icon: &launcher_icon,
            listed: true,
        },
        desktop::Entry { id: "sb4-game", name: "Starship", comment: "The game, started from the launcher", program: &game, icon: &game_icon, listed: false },
    ];
    match desktop::install(&entries) {
        Ok(files) => {
            for file in files {
                println!("wrote {}", file.display());
            }
            println!("The launcher is in your desktop's app menu as FaceShip Archipelago Launcher.");
        }
        Err(e) => println!("note: {e}; start the launcher from target/release/sb4-launcher"),
    }
}

/// Fetches the kits in `kits` into the checkout's `hd/kits`, each told of as it goes; the names
/// of those that could not be had.
fn fetch_kits(root: &Path, kits: &[&sb4_kits::Kit]) -> Vec<String> {
    let dir = sb4_hd::kits_dir_in_checkout(root);
    let mut failed = Vec::new();
    for kit in kits {
        if sb4_kits::fetch(&[kit], &dir).is_err() {
            failed.push(kit.id.to_string());
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sb4-build-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn asks(parts: &[Part], defaults: &Wanted, typed: &str) -> (Vec<(Part, bool)>, String) {
        let mut out = Vec::new();
        let answers = ask(parts, defaults, &mut typed.as_bytes(), &mut out);
        (answers, String::from_utf8(out).unwrap())
    }

    #[test]
    fn the_question_tells_what_each_part_is_and_takes_a_yes_or_no_or_the_default() {
        let defaults = Wanted { hd: false, fsr: true, xess: true, dlss: false };
        let (answers, shown) = asks(&[Part::Hd, Part::Dlss, Part::Fsr], &defaults, "y\n\nmaybe\nNo\n");
        // HD yes; DLSS: the empty line is its default, no; FSR: "maybe" asked again, then No.
        assert_eq!(answers, [(Part::Hd, true), (Part::Dlss, false), (Part::Fsr, false)]);
        assert!(shown.contains("[y/N]") && shown.contains("[Y/n]"), "the default is shown: {shown}");
        assert!(shown.contains("Please answer y or n."), "{shown}");
        // What each is for, how long or how big, and NVIDIA's words where DLSS is chosen.
        assert!(shown.contains("takes") || shown.contains("about 50 minutes"), "{shown}");
        assert!(shown.contains("276 MB") && shown.contains("Ray Reconstruction") && shown.contains("driver updater runs at each start"), "{shown}");
        assert!(shown.contains("sb4 build --hd"), "how to add it later: {shown}");
        // The end of the input answers with the defaults.
        let (answers, _) = asks(&[Part::Hd, Part::Fsr], &defaults, "");
        assert_eq!(answers, [(Part::Hd, false), (Part::Fsr, true)]);
        assert!(asks(&[], &defaults, "y\n").0.is_empty());
    }

    #[test]
    fn the_questions_are_broken_into_lines_a_terminal_shows_whole() {
        let wrapped = wrap(&describe(Part::Dlss), 78);
        assert!(wrapped.lines().count() > 3 && wrapped.lines().all(|line| line.len() <= 78), "{wrapped}");
        assert_eq!(wrapped.split_whitespace().collect::<Vec<_>>(), describe(Part::Dlss).split_whitespace().collect::<Vec<_>>(), "no word lost");
        assert_eq!(wrap("", 78), "");
        assert_eq!(wrap("one-long-word-that-does-not-fit", 5), "one-long-word-that-does-not-fit");
    }

    #[test]
    fn nothing_is_asked_where_nobody_is_typing_and_the_choices_are_kept_only_when_made() {
        let root = dir("settle");
        let none = Options::default();
        // Not a terminal: the defaults, and nothing to keep. DLSS follows the card (where there are
        // kits).
        let (choices, wanted, changed) = settle(&root, &none, false, &mut "y\ny\ny\ny\n".as_bytes(), &mut Vec::new(), &|| true);
        assert_eq!((choices, changed), (Choices::default(), false));
        assert_eq!(wanted, Wanted { hd: false, fsr: KITS, xess: KITS, dlss: KITS });
        let (_, wanted, _) = settle(&root, &none, false, &mut "".as_bytes(), &mut Vec::new(), &|| false);
        assert!(!wanted.dlss && !wanted.hd);
        if !KITS {
            // Where the kits are not programs of the system, none is asked about or wanted, even
            // one the command line names.
            let mut given = Options::default();
            given.given.set(Part::Dlss, true);
            let mut out = Vec::new();
            let (_, wanted, _) = settle(&root, &given, true, &mut "n\n".as_bytes(), &mut out, &|| true);
            assert!(!wanted.any_kit() && !wanted.hd);
            let shown = String::from_utf8(out).unwrap();
            assert!(!shown.contains("AMD FSR") && !shown.contains("Intel XeSS") && !shown.contains("NVIDIA DLSS"), "{shown}");
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        // The command line decides what it names, is kept, and the rest is asked.
        let mut given = Options::default();
        given.given.set(Part::Hd, false);
        given.given.set(Part::Dlss, true);
        let mut out = Vec::new();
        let (choices, wanted, changed) = settle(&root, &given, true, &mut "n\nn\n".as_bytes(), &mut out, &|| false);
        assert!(changed);
        assert_eq!(choices, Choices { hd: Some(false), fsr: Some(false), xess: Some(false), dlss: Some(true) });
        assert_eq!(wanted, Wanted { hd: false, fsr: false, xess: false, dlss: true });
        let shown = String::from_utf8(out).unwrap();
        assert!(shown.contains("AMD FSR") && shown.contains("Intel XeSS") && !shown.contains("HD texture pack") && !shown.contains("NVIDIA DLSS"), "only what is undecided: {shown}");
        // Kept, and not asked again.
        choices.write(&root).unwrap();
        let (again, wanted_again, changed) = settle(&root, &none, true, &mut "y\ny\ny\ny\n".as_bytes(), &mut Vec::new(), &|| false);
        assert_eq!((again, wanted_again, changed), (choices, wanted, false));
        // --no-kits leaves every kit out this time, and keeps nothing of it.
        let (kept, wanted, changed) = settle(&root, &Options { no_kits: true, ..Options::default() }, false, &mut "".as_bytes(), &mut Vec::new(), &|| true);
        assert!(!wanted.any_kit() && kept == choices && !changed);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn turning_the_pack_off_asks_nothing_of_it_and_touches_nothing_of_it() {
        let root = dir("hd-off");
        let pack = sb4_hd::pack_dir_in_checkout(&root);
        std::fs::create_dir_all(&pack).unwrap();
        let manifest = sb4_hd::Manifest { version: sb4_hd::PACK_VERSION, model: "m".into(), textures: 7 };
        std::fs::write(pack.join(sb4_hd::MANIFEST), manifest.to_text()).unwrap();
        std::fs::write(pack.join("0000000000000001.dds"), b"dds").unwrap();
        let mut options = Options::default();
        options.given.set(Part::Hd, false);
        let (_, wanted, _) = settle(&root, &options, false, &mut "".as_bytes(), &mut Vec::new(), &|| false);
        assert!(!wanted.hd);
        assert_eq!(step_count(&wanted) + 1, step_count(&Wanted { hd: true, ..wanted }), "no pack step");
        let lines = plan_lines(&wanted, &root, true);
        assert!(lines[0].contains("no") && lines[0].contains("already made stays in use"), "{lines:?}");
        // The finished pack is as it was, and in use, and the summary says so and how to update it.
        assert!(sb4_hd::is_complete(&pack) && pack.join("0000000000000001.dds").is_file());
        let said = summary(&root, &wanted, false, &[], false).join("\n");
        assert!(said.contains("not updated; the pack made earlier (7 textures) stays in use") && said.contains("sb4 build --hd"), "{said}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_account_says_what_was_installed_and_what_was_not_and_how_to_add_it() {
        let root = dir("summary");
        let wanted = Wanted { hd: false, fsr: true, xess: true, dlss: false };
        let kits = sb4_hd::kits_dir_in_checkout(&root);
        std::fs::create_dir_all(kits.join("fsr")).unwrap();
        std::fs::write(kits.join("fsr").join(sb4_hd::KIT_STAMP), b"x").unwrap();
        let said = summary(&root, &wanted, false, &["xess".to_string()], false).join("\n");
        assert!(said.contains("HD texture pack") && said.contains("no. Add it with `sb4 build --hd`"), "{said}");
        if KITS {
            assert!(said.contains("AMD FSR") && said.contains("yes"), "{said}");
            assert!(said.contains("Intel XeSS") && said.contains("not fetched (it could not be)") && said.contains("sb4 build --xess"), "{said}");
            assert!(said.contains("NVIDIA DLSS") && said.contains("sb4 build --dlss") && said.contains("276 MB"), "{said}");
        } else {
            // Elsewhere each kit says why it is not there, and nothing says how to add one.
            for kit in ["NVIDIA DLSS", "AMD FSR", "Intel XeSS"] {
                assert!(said.lines().any(|line| line.contains(kit) && line.contains("the kits are Windows programs")), "{said}");
            }
            assert!(!said.contains("sb4 build --dlss") && !said.contains("sb4 build --xess"), "{said}");
        }
        assert!(summary(&root, &wanted, true, &[], false).join("\n").contains("sb4 hd-pack"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failed_build_says_what_to_do() {
        assert!(explain_failure("error: linking failed\n = note: LINK : fatal error LNK1104: cannot open file").unwrap().contains("too deep"));
        assert!(explain_failure("error: failed to write: Access is denied. (os error 5)").unwrap().contains("close the launcher and the game"));
        assert!(explain_failure("error: No space left on device (os error 28)").unwrap().contains("drive is full"));
        assert!(explain_failure("error: failed to download `x`\n  Could not resolve host: index.crates.io").unwrap().contains("network"));
        assert!(explain_failure("error: linker `link.exe` not found").unwrap().contains("Build Tools"));
        assert_eq!(explain_failure("error[E0308]: mismatched types"), None);
    }

    /// A program that prints on both its outputs and ends with `code`.
    fn shell(script: &str) -> (&'static str, Vec<OsString>) {
        if cfg!(windows) { ("cmd", vec!["/C".into(), script.into()]) } else { ("sh", vec!["-c".into(), script.into()]) }
    }

    #[test]
    fn a_program_run_beside_others_is_taken_in_line_by_line_and_its_failure_explained() {
        let here = std::env::temp_dir();
        let (program, args) = shell("echo first line& echo second line 1>&2& exit 0");
        let script = if cfg!(windows) { args } else { shell("echo first line; echo second line >&2").1 };
        assert!(run_tagged("test", "a step", &here, program, &script, &[]).is_ok());
        // Failing, with what a full drive prints: the error says what to do.
        let (program, args) = if cfg!(windows) { shell("echo error: No space left on device (os error 112) 1>&2& exit 3") } else { shell("echo 'error: No space left on device (os error 28)' >&2; exit 3") };
        let error = run_tagged("test", "building the game", &here, program, &args, &[]).unwrap_err();
        assert!(error.starts_with("building the game failed") && error.contains("drive is full"), "{error}");
        // Failing for another reason: no advice that does not fit.
        let (program, args) = if cfg!(windows) { shell("echo error[E0308]: mismatched types 1>&2& exit 1") } else { shell("echo 'error[E0308]: mismatched types' >&2; exit 1") };
        let error = run_tagged("test", "building the launcher", &here, program, &args, &[]).unwrap_err();
        assert!(error.starts_with("building the launcher failed") && !error.contains("Free some") && !error.contains("close the launcher"), "{error}");
        // A program that is not there.
        let error = run_tagged("test", "a step", &here, "sb4-no-such-program", &[], &[]).unwrap_err();
        assert!(error.contains("could not start sb4-no-such-program"), "{error}");
        // What it is given in its environment reaches it.
        let (program, args) = if cfg!(windows) { shell("if \"%SB4_TEST_JOBS%\"==\"3\" (exit 0) else (exit 9)") } else { shell("test \"$SB4_TEST_JOBS\" = 3") };
        assert!(run_tagged("test", "a step", &here, program, &args, &[("SB4_TEST_JOBS", "3".to_string())]).is_ok());
    }

    #[test]
    fn cargo_is_found_where_rustup_puts_it_when_the_path_lacks_it() {
        let bin = dir("cargo-home").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let name = format!("cargo{}", std::env::consts::EXE_SUFFIX);
        assert_eq!(find_on_path("cargo", Some(bin.as_os_str())), None, "an empty folder");
        std::fs::write(bin.join(&name), b"x").unwrap();
        assert_eq!(find_on_path("cargo", Some(bin.as_os_str())), Some(bin.join(&name)));
        let path = std::env::join_paths([PathBuf::from("/nowhere"), bin.clone()]).unwrap();
        assert_eq!(find_on_path("cargo", Some(path.as_os_str())), Some(bin.join(&name)), "second in the list");
        assert_eq!(find_on_path("cargo", None), None);
        let _ = std::fs::remove_dir_all(bin.parent().unwrap());
    }

    #[test]
    fn a_checkout_in_a_deep_folder_gets_cargo_files_in_a_short_one() {
        let deep = PathBuf::from(format!("C:\\{}", "a-folder\\".repeat(14)));
        let short = PathBuf::from("C:\\Starship");
        assert_eq!(long_checkout(&deep), cfg!(windows));
        assert!(!long_checkout(&short));
        if cfg!(windows) && std::env::var_os("CARGO_BUILD_BUILD_DIR").is_none() {
            let env = child_env(&deep, "cargo");
            assert!(env.iter().any(|(name, value)| name == "CARGO_BUILD_BUILD_DIR" && value.to_string_lossy().contains("{workspace-path-hash}")));
            assert!(child_env(&short, "cargo").iter().all(|(name, _)| name != "CARGO_BUILD_BUILD_DIR"));
            assert!(child_env(&deep, "sb4").is_empty(), "only cargo is told");
        }
    }

    #[test]
    fn a_folder_that_is_too_deep_is_found_before_the_build_starts() {
        let root = dir("deep");
        let deep = root.join("crates").join("render").join("src");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("some_file.rs"), b"x").unwrap();
        // Build output and the player's game files are not counted.
        let output = root.join("target").join("release").join("a-long-name-".repeat(8)).join("another-long-name-".repeat(6));
        std::fs::create_dir_all(&output).unwrap();
        std::fs::write(output.join("x"), b"x").unwrap();
        let longest = longest_path(&root);
        assert_eq!(longest, root.join("crates").join("render").join("src").join("some_file.rs").as_os_str().len());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_games_code_is_made_again_only_when_what_it_depends_on_changed() {
        let root = dir("stamp");
        let (dol, config, code) = (root.join("main.dol"), root.join("sb4.cfg"), root.join("code"));
        std::fs::write(&dol, b"dol one").unwrap();
        std::fs::write(&config, b"hook 1").unwrap();
        let stamp = recompile_stamp(&dol, &config, 96).unwrap();
        assert_eq!(recompile_stamp(&dol, &config, 96).as_deref(), Some(stamp.as_str()), "the same inputs, the same stamp");
        // Nothing there yet, then all of it (the first and last part crates and the table).
        assert!(!code_is_current(&code, Some(&stamp)));
        for part in ["p000", "p095", "table"] {
            std::fs::create_dir_all(code.join(part).join("src")).unwrap();
            std::fs::write(code.join(part).join("Cargo.toml"), b"x").unwrap();
        }
        assert!(!code_is_current(&code, Some(&stamp)), "made, but not noted as made from these");
        std::fs::write(code.join(CODE_STAMP), &stamp).unwrap();
        assert!(code_is_current(&code, Some(&stamp)));
        // Another game file, another configuration, another number of parts: made again.
        std::fs::write(&dol, b"dol two").unwrap();
        assert!(!code_is_current(&code, recompile_stamp(&dol, &config, 96).as_deref()));
        std::fs::write(&dol, b"dol one").unwrap();
        std::fs::write(&config, b"hook 2").unwrap();
        assert!(!code_is_current(&code, recompile_stamp(&dol, &config, 96).as_deref()));
        std::fs::write(&config, b"hook 1").unwrap();
        assert!(!code_is_current(&code, recompile_stamp(&dol, &config, 64).as_deref()));
        assert!(code_is_current(&code, recompile_stamp(&dol, &config, 96).as_deref()));
        // A crate gone is made again; a stamp that cannot be made means making them.
        std::fs::remove_dir_all(code.join("p095")).unwrap();
        assert!(!code_is_current(&code, Some(&stamp)));
        assert_eq!(recompile_stamp(&root.join("none.dol"), &config, 96), None);
        assert!(!code_is_current(&code, None));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_game_folder_says_how_to_get_one() {
        let root = dir("nogame");
        let wanted = Wanted::default();
        let error = preflight(&root, &root.join("extracted"), &wanted).unwrap_err().to_string();
        // (A machine without cargo says that first: both say what to do.)
        assert!(error.contains("cargo was not found") || (error.contains("no game folder") && error.contains("sb4 extract")), "{error}");
        std::fs::create_dir_all(root.join("extracted")).unwrap();
        let error = preflight(&root, &root.join("extracted"), &wanted).unwrap_err().to_string();
        assert!(error.contains("cargo was not found") || error.contains("sys/main.dol"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_running_program_is_found_before_the_build_starts() {
        let root = dir("running");
        let release = root.join("target").join("release");
        std::fs::create_dir_all(&release).unwrap();
        let exe = release.join(format!("sb4-launcher{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&exe, b"x").unwrap();
        assert!(running_programs(&root).is_empty(), "a file that can be written is not running");
        #[cfg(windows)]
        {
            // Windows holds a running program's file; opening it without sharing does the same.
            use std::os::windows::fs::OpenOptionsExt;
            let _held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&exe).unwrap();
            assert_eq!(running_programs(&root), [exe.clone()]);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_game_is_compiled_as_many_at_a_time_as_the_memory_holds() {
        // Plenty of memory: one per core. Little: fewer, never below two, never above the cores.
        assert_eq!(game_jobs(16, Some(64.0)), 16);
        assert_eq!(game_jobs(16, Some(8.0)), 8);
        assert_eq!(game_jobs(16, Some(2.0)), 2, "at least two");
        assert_eq!(game_jobs(4, Some(64.0)), 4);
        assert_eq!(game_jobs(1, Some(0.5)), 2, "two at least");
        assert_eq!(game_jobs(12, None), 12, "not told: as before");
        if cfg!(windows) {
            assert!(free_memory_gb().is_some_and(|gb| gb > 0.0));
        }
    }

    #[test]
    fn a_build_needs_only_the_room_for_what_is_not_there_yet() {
        let root = dir("room");
        let none = Wanted::default();
        let clean = needed_gb(&root, &none);
        assert!((3.0..6.0).contains(&clean), "a clean build is about 4 GB, not 12: {clean}");
        // Programs built before: a rebuild or an update needs little more than a margin.
        let suffix = std::env::consts::EXE_SUFFIX;
        for exe in [root.join("target").join("release").join(format!("sb4-launcher{suffix}")), root.join("game").join("target").join("release").join(format!("sb4-game{suffix}"))] {
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(&exe, b"x").unwrap();
        }
        let rebuild = needed_gb(&root, &none);
        assert!(rebuild <= 1.5, "{rebuild}");
        // A kit or the pack adds its room only while it is missing.
        let dlss = Wanted { dlss: true, ..Wanted::default() };
        let hd = Wanted { hd: true, ..Wanted::default() };
        assert!(needed_gb(&root, &dlss) > rebuild + 0.5);
        assert!(needed_gb(&root, &hd) >= rebuild + 4.0);
        std::fs::create_dir_all(root.join("hd").join("kits").join("dlss")).unwrap();
        std::fs::create_dir_all(root.join("hd").join("pack")).unwrap();
        assert_eq!(needed_gb(&root, &dlss), rebuild);
        assert_eq!(needed_gb(&root, &hd), rebuild);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_free_space_of_a_drive_is_told() {
        let free = free_space_gb(&std::env::temp_dir().join("not-made-yet").join("deeper"));
        assert!(free.is_some_and(|gb| gb > 0.0));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_build_has_four_steps_without_the_pack_and_the_account_names_the_app() {
        let wanted = Wanted { hd: false, ..Wanted::default() };
        // Recompiling, the launcher and the game, SDL, the app.
        assert_eq!(step_count(&wanted), 4);
        let root = dir("mac-app");
        let said = summary(&root, &wanted, false, &[], false).join("\n");
        assert!(said.contains("no: run `sb4 app`"), "{said}");
        let app = crate::bundle::app_path(&root);
        std::fs::create_dir_all(&app).unwrap();
        assert!(summary(&root, &wanted, false, &[], false).join("\n").contains("yes: target/release/Starship.app"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
