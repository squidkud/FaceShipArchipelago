//! The setup program's window: Starship's setup in one small window, for the release's setup
//! programs (built with the `gui` feature). One page asks what `setup.rs` asks in a terminal (the
//! game, where Starship goes, the optional parts) and says what is installed first. Install runs
//! this program again, out of sight, as `setup --yes --no-start ...` with the answers, and the
//! window shows how far that has got from what it prints; at the end Play starts the launcher.
//! The window is drawn with Vulkan (Metal on macOS); where none can be opened, setup asks its
//! questions in a terminal instead.

use crate::build;
use crate::setup::{self, Game};
use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Rounding, Stroke, TextStyle, vec2};
use sb4_hd::choices::{Choices, Part, Wanted};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The Starship star: the window's icon and the picture at its top.
const STAR: &[u8] = include_bytes!("../setup-icon.png");

const SIZE: [f32; 2] = [560.0, 610.0];

// The star's colours.
const NAVY: Color32 = Color32::from_rgb(9, 20, 48);
const PANEL: Color32 = Color32::from_rgb(17, 33, 74);
const FIELD: Color32 = Color32::from_rgb(28, 49, 102);
const HOVER: Color32 = Color32::from_rgb(40, 70, 138);
const BLUE: Color32 = Color32::from_rgb(24, 108, 255);
const ORANGE: Color32 = Color32::from_rgb(255, 124, 28);
const TEXT: Color32 = Color32::from_rgb(234, 240, 252);
const DIM: Color32 = Color32::from_rgb(150, 166, 206);
const GOOD: Color32 = Color32::from_rgb(98, 216, 148);
const WARN: Color32 = Color32::from_rgb(255, 192, 84);
const BAD: Color32 = Color32::from_rgb(255, 120, 120);

/// Opens the window and runs setup in it. False when no window could be opened here (no display,
/// no Vulkan), so that the questions are asked in a terminal instead.
pub fn run() -> bool {
    let Some((rgba, width, height)) = decode_png(STAR) else { return false };
    let backends = if cfg!(target_os = "macos") { eframe::wgpu::Backends::METAL } else { eframe::wgpu::Backends::VULKAN };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("FaceShip Archipelago {} setup", env!("CARGO_PKG_VERSION")))
            .with_app_id("starship-setup")
            .with_inner_size(SIZE)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(Arc::new(egui::IconData { rgba: rgba.clone(), width, height })),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration { supported_backends: backends, ..Default::default() },
        centered: true,
        ..Default::default()
    };
    // Once the window is up, setup has started there: an error after that is not a reason to
    // start again in a terminal.
    let opened = Arc::new(AtomicBool::new(false));
    let flag = opened.clone();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        eframe::run_native(
            "FaceShip Archipelago setup",
            options,
            Box::new(move |cc| {
                flag.store(true, Ordering::SeqCst);
                Ok(Box::new(Setup::new(cc, &rgba, width, height)))
            }),
        )
    }));
    matches!(result, Ok(Ok(()))) || opened.load(Ordering::SeqCst)
}

/// A PNG file as RGBA pixels, with its width and height.
fn decode_png(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(frame.buffer_size());
    let rgba = match frame.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::Rgb => pixels.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => pixels.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some((rgba, frame.width, frame.height))
}

// ---------------------------------------------------------------------------------------------
// What is chosen
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Choose,
    Working,
    Done,
}

/// What is looked for when the window opens, away from it: the copies of the game in the usual
/// places, what building needs that is missing, and whether there is an NVIDIA card (DLSS's
/// default).
struct Scan {
    games: Vec<PathBuf>,
    installs: Result<Vec<(String, bool)>, String>,
    nvidia: bool,
}

fn scan() -> Scan {
    let installs = setup::planned_installs()
        .map(|list| list.iter().map(|install| (install.describe(), install.is_microsoft())).collect())
        .map_err(|e| capital(&e.to_string()));
    Scan { games: setup::found_games(), installs, nvidia: sb4_hd::choices::nvidia_card() }
}

enum GameState {
    NotChosen,
    Ready,
    Bad(String),
}

enum KeyState {
    NotNeeded,
    Needed,
    Ready(PathBuf),
    Bad(String),
}

/// What a file picker is for.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Image,
    GameFolder,
    Key,
    Folder,
}

/// What the player did on this frame, done once the page is drawn.
enum Action {
    Pick(Pick),
    Game(PathBuf),
    Install,
    Stop,
    KeepGoing,
    Play,
    Back,
    Close,
}

/// How setup ended.
struct Finished {
    ok: bool,
    message: String,
    took: Duration,
    root: Option<PathBuf>,
    /// What the game still needs from the system before it can start.
    note: Option<String>,
    log: Vec<String>,
}

struct Setup {
    star: egui::TextureHandle,
    page: Page,
    scan: Option<Receiver<Scan>>,
    games: Vec<PathBuf>,
    /// What is installed first, each with whether it is Microsoft's (and so its licence); `None`
    /// while it is still looked at.
    installs: Option<Result<Vec<(String, bool)>, String>>,
    nvidia: bool,
    /// The folder chosen, and where Starship really goes in it, with whether the source is
    /// unpacked there (not into a git checkout).
    folder: PathBuf,
    root: Result<(PathBuf, bool), String>,
    have_game: bool,
    game: Option<PathBuf>,
    game_state: GameState,
    key: KeyState,
    wanted: Wanted,
    /// Whether the player changed an optional part: the defaults found later do not undo it.
    touched: bool,
    /// The drive space all of it takes and what is free there, worked out when a choice changes.
    space: Option<(f64, Option<f64>)>,
    shortcuts: bool,
    picking: Option<Receiver<(Pick, Option<PathBuf>)>>,
    /// A path being typed in, where there is no file picker (a Linux desktop without zenity or
    /// kdialog).
    typing: Option<(Pick, String)>,
    work: Option<Work>,
    asking_stop: bool,
    stopping: bool,
    /// Closing once the work is stopped.
    closing: bool,
    finished: Option<Finished>,
}

impl Setup {
    fn new(cc: &eframe::CreationContext<'_>, rgba: &[u8], width: u32, height: u32) -> Setup {
        style(&cc.egui_ctx);
        let picture = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba);
        let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
        let star = cc.egui_ctx.load_texture("star", picture, options);
        let mut setup = Setup {
            star,
            page: Page::Choose,
            scan: None,
            games: Vec::new(),
            installs: None,
            nvidia: false,
            folder: PathBuf::new(),
            root: Err(String::new()),
            have_game: false,
            game: None,
            game_state: GameState::NotChosen,
            key: KeyState::NotNeeded,
            wanted: Wanted::default(),
            touched: false,
            space: None,
            shortcuts: cfg!(windows),
            picking: None,
            typing: None,
            work: None,
            asking_stop: false,
            stopping: false,
            closing: false,
            finished: None,
        };
        setup.set_folder(setup::suggested_folder());
        setup.rescan(&cc.egui_ctx);
        setup
    }

    fn rescan(&mut self, ctx: &egui::Context) {
        let (send, receive) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(scan());
            ctx.request_repaint();
        });
        self.installs = None;
        self.scan = Some(receive);
    }

    fn scanned(&mut self, scan: Scan) {
        self.installs = Some(scan.installs);
        self.nvidia = scan.nvidia;
        self.games = scan.games;
        if !self.touched {
            self.wanted = self.defaults();
        }
        if self.game.is_none()
            && let Some(first) = self.games.first().cloned()
        {
            self.set_game(first);
        }
        self.space = self.space();
    }

    /// The optional parts as chosen before in this folder, else as they come.
    fn defaults(&self) -> Wanted {
        let Ok((root, _)) = &self.root else { return Wanted::default() };
        let choices = Choices::read(root);
        let mut wanted = choices.wanted(root, choices.dlss.is_none() && self.nvidia);
        if !build::KITS {
            (wanted.fsr, wanted.xess, wanted.dlss) = (false, false, false);
        }
        wanted
    }

    fn set_folder(&mut self, folder: PathBuf) {
        self.folder = std::path::absolute(&folder).unwrap_or(folder);
        self.root = setup::resolve_folder(&self.folder).map_err(|e| capital(&e));
        self.have_game = matches!(&self.root, Ok((root, _)) if setup::extracted_game(root).is_some());
        if !self.touched {
            self.wanted = self.defaults();
        }
        self.space = self.space();
    }

    fn set_game(&mut self, path: PathBuf) {
        self.key = KeyState::NotNeeded;
        self.game_state = match setup::identify(&path) {
            Ok(Game::Image(image)) => match setup::needs_key(&image) {
                Ok(false) => GameState::Ready,
                Ok(true) => {
                    self.key = match setup::find_key_file(&image) {
                        Some(file) => KeyState::Ready(file),
                        None => KeyState::Needed,
                    };
                    GameState::Ready
                }
                Err(e) => GameState::Bad(capital(&e.to_string())),
            },
            Ok(Game::Folder(_)) => GameState::Ready,
            Err(e) => GameState::Bad(capital(&e)),
        };
        self.game = Some(path);
    }

    fn set_key(&mut self, file: PathBuf) {
        let Some(image) = &self.game else { return };
        self.key = match setup::check_key_file(image, &file) {
            Ok(()) => KeyState::Ready(file),
            Err(e) => KeyState::Bad(capital(&e)),
        };
    }

    /// Why Install cannot be pressed yet, if it cannot.
    fn not_ready(&self) -> Option<String> {
        match &self.installs {
            None => return Some("Looking at what building needs…".into()),
            Some(Err(e)) => return Some(e.clone()),
            Some(Ok(_)) => {}
        }
        if let Err(e) = &self.root {
            return Some(e.clone());
        }
        if self.have_game {
            return None;
        }
        match (&self.game_state, &self.key) {
            (GameState::NotChosen, _) => Some("Choose your game first.".into()),
            (GameState::Bad(_), _) => Some("Choose a copy of Super Mario Galaxy 2 (USA).".into()),
            (_, KeyState::Needed | KeyState::Bad(_)) => Some("Choose the Wii common key first.".into()),
            _ => None,
        }
    }

    /// The drive space all of it takes, and what is free there.
    fn space(&self) -> Option<(f64, Option<f64>)> {
        let Ok((root, _)) = &self.root else { return None };
        let mut need = build::needed_gb(root, &self.wanted);
        if !self.have_game {
            need += setup::GAME_GB;
        }
        if matches!(&self.installs, Some(Ok(list)) if list.iter().any(|(what, _)| what.starts_with("Rust"))) {
            need += setup::RUST_GB;
        }
        Some((need, build::free_space_gb(root)))
    }

    fn start(&mut self, ctx: &egui::Context) {
        let Ok((root, _)) = &self.root else { return };
        let root = root.clone();
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => return self.fail(format!("This program's own file was not found: {e}"), Some(root)),
        };
        let mut command = Command::new(exe);
        command.args(["setup", "--yes", "--no-start", "--out"]).arg(&root);
        for part in Part::ALL {
            if build::KITS || !part.is_kit() {
                command.arg(format!("--{}{}", if self.wanted.get(part) { "" } else { "no-" }, part.id()));
            }
        }
        if cfg!(windows) && !self.shortcuts {
            command.arg("--no-shortcuts");
        }
        if !self.have_game
            && let Some(game) = &self.game
        {
            if let KeyState::Ready(key) = &self.key {
                command.arg("--common-key").arg(key);
            }
            command.arg(game);
        }
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // Its own process group, which Stop ends with everything it started.
            command.process_group(0);
        }
        match Work::start(command, self.wanted.hd, ctx.clone()) {
            Ok(work) => {
                self.work = Some(work);
                self.stopping = false;
                self.page = Page::Working;
            }
            Err(e) => self.fail(format!("Setup could not start its work: {e}"), Some(root)),
        }
    }

    fn fail(&mut self, message: String, root: Option<PathBuf>) {
        self.finished = Some(Finished { ok: false, message, took: Duration::ZERO, root, note: None, log: Vec::new() });
        self.page = Page::Done;
    }

    /// Setup's work has ended: how it went, from what it printed.
    fn finish(&mut self, ctx: &egui::Context) {
        let Some(work) = self.work.take() else { return };
        self.asking_stop = false;
        if self.closing {
            // The window was closed while it worked, and the player agreed to stop.
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let progress = work.progress.lock().unwrap();
        let ok = progress.exit == Some(true) && !self.stopping;
        let root = progress.root.clone().or_else(|| self.root.as_ref().ok().map(|(root, _)| root.clone()));
        if let Some(root) = root.as_ref().filter(|root| root.is_dir()) {
            let _ = std::fs::write(root.join(setup::LOG), progress.log.join("\n") + "\n");
        }
        let message = if ok {
            String::new()
        } else if self.stopping {
            "Setup was stopped. What it did is kept: run it again to finish.".into()
        } else {
            progress.error.as_deref().map(capital).unwrap_or_else(|| "Setup stopped with an error: the details below say what happened.".into())
        };
        let note = if ok { root.as_deref().and_then(setup::missing_to_play) } else { None };
        if ok && let Some(root) = &root {
            setup::remember_folder(root);
        }
        let log = progress.log.iter().rev().take(400).rev().cloned().collect();
        self.finished = Some(Finished { ok, message, took: work.started.elapsed(), root, note, log });
        self.page = Page::Done;
    }

    fn act(&mut self, action: Action, ctx: &egui::Context, frame: &eframe::Frame) {
        match action {
            Action::Pick(kind) => self.pick(kind, frame),
            Action::Game(path) => self.set_game(path),
            Action::Install => self.start(ctx),
            Action::Stop => {
                if let Some(work) = &self.work {
                    work.stop();
                    self.stopping = true;
                }
                self.asking_stop = false;
                if self.closing {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Action::KeepGoing => {
                self.asking_stop = false;
                self.closing = false;
            }
            Action::Play => {
                if let Some(root) = self.finished.as_ref().and_then(|f| f.root.clone()) {
                    match setup::start_launcher(&setup::launcher_path(&root), &root) {
                        Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => {
                            if let Some(finished) = &mut self.finished {
                                finished.note = Some(format!("The launcher could not be started: {e}"));
                            }
                        }
                    }
                }
            }
            Action::Back => {
                self.finished = None;
                self.page = Page::Choose;
                let folder = self.folder.clone();
                self.set_folder(folder);
                self.rescan(ctx);
            }
            Action::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    // -----------------------------------------------------------------------------------------
    // File pickers
    // -----------------------------------------------------------------------------------------

    fn pick(&mut self, kind: Pick, frame: &eframe::Frame) {
        let start = match kind {
            Pick::Folder => self.folder.parent().map(Path::to_path_buf),
            _ => self.game.as_ref().and_then(|game| game.parent().map(Path::to_path_buf)),
        };
        #[cfg(any(windows, target_os = "macos"))]
        {
            let picked = pick_native(kind, start.as_deref(), frame);
            self.picked(kind, picked);
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = frame;
            if !linux_picker_found() {
                self.typing = Some((kind, String::new()));
                return;
            }
            let (send, receive) = channel();
            std::thread::spawn(move || {
                let _ = send.send((kind, pick_linux(kind, start.as_deref())));
            });
            self.picking = Some(receive);
        }
    }

    fn picked(&mut self, kind: Pick, path: Option<PathBuf>) {
        let Some(path) = path else { return };
        match kind {
            Pick::Image | Pick::GameFolder => self.set_game(path),
            Pick::Key => self.set_key(path),
            Pick::Folder => self.set_folder(path),
        }
    }

    /// Files dropped on the window: a small one is the key where one is needed, anything else
    /// the game.
    fn dropped(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            let small = std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= 128);
            if small && matches!(self.key, KeyState::Needed | KeyState::Bad(_)) {
                self.set_key(path);
            } else {
                self.set_game(path);
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Pages
    // -----------------------------------------------------------------------------------------

    fn header(&self, ui: &mut egui::Ui, line: &str) {
        ui.horizontal(|ui| {
            let star = egui::load::SizedTexture::from_handle(&self.star);
            ui.add(egui::Image::new(star).fit_to_exact_size(vec2(58.0, 58.0)));
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new("FaceShip Archipelago").size(27.0).strong().color(TEXT));
                ui.label(RichText::new(line).color(DIM));
            });
        });
        ui.add_space(12.0);
    }

    fn choose_page(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        self.header(ui, &format!("Setup {}: builds the game from your own copy", env!("CARGO_PKG_VERSION")));

        card(ui, "Your game", |ui| {
            if self.have_game {
                status(ui, "✔", GOOD, "Your game's files are in this folder already.");
                return;
            }
            ui.label(RichText::new("Use a US copy of the game (ID SB4E01). Best: the extracted game folder (in Dolphin: right-click the game, Properties, Filesystem, Extract Entire Disc).").small().color(WARN));
            match &self.game_state {
                GameState::NotChosen => {
                    ui.label(RichText::new("Choose your extracted game folder (best) or your disc image (ISO, WBFS, CISO, WIA or RVZ), or drop it on this window.").color(DIM));
                }
                GameState::Ready => {
                    if let Some(game) = &self.game {
                        // A disc image by its name, in its folder; a game folder by its path.
                        if game.is_dir() {
                            status(ui, "✔", GOOD, "Your extracted game folder");
                            ui.add(egui::Label::new(RichText::new(game.display().to_string()).small().color(DIM)).truncate());
                        } else {
                            let name = game.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| game.display().to_string());
                            status(ui, "✔", GOOD, &name);
                            if let Some(dir) = game.parent() {
                                ui.add(egui::Label::new(RichText::new(dir.display().to_string()).small().color(DIM)).truncate());
                            }
                        }
                    }
                }
                GameState::Bad(e) => status(ui, "✖", BAD, e),
            }
            if self.games.len() > 1 {
                let shown = self.game.as_ref().and_then(|g| g.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                egui::ComboBox::from_id_salt("found")
                    .selected_text(shown)
                    .width(ui.available_width() - 8.0)
                    .show_ui(ui, |ui| {
                        for found in &self.games {
                            let selected = self.game.as_ref() == Some(found);
                            if ui.selectable_label(selected, found.display().to_string()).clicked() && !selected {
                                *action = Some(Action::Game(found.clone()));
                            }
                        }
                    });
            }
            ui.horizontal(|ui| {
                if ui.button("Choose disc image…").clicked() {
                    *action = Some(Action::Pick(Pick::Image));
                }
                if ui.button("Choose game folder…").clicked() {
                    *action = Some(Action::Pick(Pick::GameFolder));
                }
            });
            match &self.key {
                KeyState::NotNeeded => {}
                KeyState::Ready(file) => {
                    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    status(ui, "✔", GOOD, &format!("Wii common key: {name}"));
                }
                KeyState::Needed | KeyState::Bad(_) => {
                    ui.add_space(4.0);
                    if let KeyState::Bad(e) = &self.key {
                        status(ui, "✖", BAD, e);
                    } else {
                        status(ui, "⚠", WARN, "This disc image is encrypted: reading it needs the Wii common key, which FaceShip Archipelago does not include.");
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Choose key file…").clicked() {
                            *action = Some(Action::Pick(Pick::Key));
                        }
                        ui.label(RichText::new("Or use an RVZ made with Dolphin: it needs no key.").small().color(DIM));
                    });
                }
            }
        });

        card(ui, "Install to", |ui| {
            path_row(ui, &self.folder.display().to_string(), || *action = Some(Action::Pick(Pick::Folder)));
            match &self.root {
                Ok((root, false)) => {
                    let _ = root;
                    ui.label(RichText::new("A git checkout of FaceShip Archipelago: it is built as it is.").small().color(DIM));
                }
                Ok((root, true)) if *root != self.folder => {
                    ui.label(RichText::new(format!("That folder has other things in it, so FaceShip Archipelago goes in {}.", root.display())).small().color(DIM));
                }
                Ok((root, true)) if setup::is_install(root) => {
                    ui.label(RichText::new("FaceShip Archipelago is here already: it is updated, and your game's files and choices are kept.").small().color(DIM));
                }
                Ok(_) => {}
                Err(e) => status(ui, "✖", BAD, e),
            }
        });

        card(ui, "Extras", |ui| {
            let mut wanted = self.wanted;
            ui.checkbox(&mut wanted.hd, "HD texture pack").on_hover_text(capital(sb4_hd::choices::HD_TIME));
            ui.label(RichText::new("Sharper textures, made on your graphics card: about 50 minutes more on a fast one.").small().color(DIM));
            if build::KITS {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut wanted.dlss, "NVIDIA DLSS").on_hover_text(sb4_hd::choices::DLSS_NOTICE);
                    ui.checkbox(&mut wanted.fsr, "AMD FSR");
                    ui.checkbox(&mut wanted.xess, "Intel XeSS");
                });
            }
            if wanted != self.wanted {
                self.wanted = wanted;
                self.touched = true;
                self.space = self.space();
            }
            if cfg!(windows) {
                ui.checkbox(&mut self.shortcuts, "Shortcuts on the desktop and in the Start menu");
            }
        });

        // A path typed in, where there is no file picker.
        if let Some((kind, text)) = &mut self.typing {
            let what = match kind {
                Pick::Image | Pick::GameFolder => "Your disc image or game folder",
                Pick::Key => "The key file",
                Pick::Folder => "Where FaceShip Archipelago goes",
            };
            let mut done = false;
            ui.horizontal(|ui| {
                ui.label(what);
                let edit = ui.add(egui::TextEdit::singleline(text).desired_width(ui.available_width() - 60.0));
                done = ui.button("Use").clicked() || (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            });
            if done {
                let (kind, text) = self.typing.take().expect("being typed");
                let path = text.trim().trim_matches(['"', '\'']).to_string();
                if !path.is_empty() {
                    self.picked(kind, Some(PathBuf::from(path)));
                }
            }
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let not_ready = self.not_ready();
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let install = egui::Button::new(RichText::new("Install").size(18.0).strong().color(Color32::WHITE)).fill(BLUE).min_size(vec2(150.0, 40.0));
                    let response = ui.add_enabled(not_ready.is_none(), install);
                    if response.clicked() {
                        *action = Some(Action::Install);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let line = match &not_ready {
                            Some(why) if self.installs.is_none() => RichText::new(why).color(DIM),
                            Some(why) => RichText::new(why).color(WARN),
                            None => RichText::new(time_line(self.wanted.hd)).color(DIM),
                        };
                        ui.add(egui::Label::new(line).wrap());
                    });
                });
            });
            ui.add_space(6.0);
            if let Some((need, free)) = self.space {
                let line = match free {
                    Some(free) if free < need => RichText::new(format!("Needs about {need:.0} GB of space, and only {free:.0} GB is free there.")).color(WARN),
                    Some(free) => RichText::new(format!("Needs about {need:.0} GB of space ({free:.0} GB free).")).color(DIM),
                    None => RichText::new(format!("Needs about {need:.0} GB of space.")).color(DIM),
                };
                ui.label(line.small());
            }
            if let Some(Ok(installs)) = &self.installs
                && !installs.is_empty()
            {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let names: Vec<&str> = installs.iter().map(|(what, _)| what.as_str()).collect();
                    ui.label(RichText::new(format!("Installed first: {}.", names.join(", "))).small().color(DIM));
                    if installs.iter().any(|(_, microsoft)| *microsoft) {
                        ui.label(RichText::new(" Installing accepts ").small().color(DIM));
                        ui.hyperlink_to(RichText::new("Microsoft's licence").small(), setup::MICROSOFT_LICENCE);
                        ui.label(RichText::new(" for them.").small().color(DIM));
                    }
                });
            }
        });
    }

    fn working_page(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        let Some(work) = &self.work else { return };
        self.header(ui, if self.stopping { "Stopping…" } else { "Setting up: this takes a while, and you can use your PC meanwhile" });
        let progress = work.progress.lock().unwrap();
        card(ui, "Progress", |ui| {
            ui.horizontal(|ui| {
                // The clock at the end of the line, and the stage in what room is left.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(clock(work.started.elapsed())).color(DIM));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let stage = if progress.stage.is_empty() { "Starting" } else { progress.stage.as_str() };
                        ui.add(egui::Label::new(RichText::new(stage).strong()).truncate());
                    });
                });
            });
            // Not animated: egui then draws every frame, for the whole build. The bar moves with
            // time (`shown`), and the clock redraws it twice a second.
            ui.add(egui::ProgressBar::new(progress.shown()).fill(BLUE));
            ui.add(egui::Label::new(RichText::new(&progress.detail).small().color(DIM)).truncate());
        });
        log_view(ui, &progress.log, false);
        drop(progress);
        ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
            if ui.add_enabled(!self.stopping, egui::Button::new("Stop").min_size(vec2(90.0, 32.0))).clicked() {
                self.asking_stop = true;
            }
        });
        let _ = action;
    }

    fn done_page(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        let Some(finished) = &self.finished else { return };
        if finished.ok {
            self.header(ui, "Setup is finished");
            card(ui, "Ready", |ui| {
                ui.label(RichText::new("✔  FaceShip Archipelago is ready to play.").size(20.0).strong().color(GOOD));
                if finished.took > Duration::ZERO {
                    ui.label(RichText::new(format!("Set up in {}.", clock(finished.took))).color(DIM));
                }
                let later = if cfg!(windows) && self.shortcuts {
                    "To play later, use the FaceShip Archipelago Launcher shortcut on your desktop or in the Start menu.".to_string()
                } else if cfg!(target_os = "linux") {
                    "To play later, start FaceShip Archipelago Launcher from your app menu.".to_string()
                } else {
                    match &finished.root {
                        Some(root) => format!("To play later, start {}.", setup::launcher_path(root).display()),
                        None => String::new(),
                    }
                };
                ui.add(egui::Label::new(RichText::new(later).color(DIM)).wrap());
                ui.add(egui::Label::new(RichText::new("To update FaceShip Archipelago later, open the launcher and use its Updates page.").small().color(DIM)).wrap());
                if let Some(note) = &finished.note {
                    ui.add_space(4.0);
                    status(ui, "⚠", WARN, note);
                }
            });
        } else {
            self.header(ui, "Setup did not finish");
            card(ui, "What happened", |ui| {
                ui.add(egui::Label::new(RichText::new(&finished.message).color(if self.stopping { WARN } else { BAD })).wrap());
                if let Some(root) = finished.root.as_ref().filter(|root| root.join(setup::LOG).is_file()) {
                    ui.add(egui::Label::new(RichText::new(format!("All it printed is in {}.", root.join(setup::LOG).display())).small().color(DIM)).wrap());
                }
            });
            log_view(ui, &finished.log, !self.stopping);
        }
        ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if finished.ok {
                        let can_play = finished.note.is_none() && finished.root.as_deref().is_some_and(|root| setup::launcher_path(root).exists());
                        let play = egui::Button::new(RichText::new("Play").size(18.0).strong().color(Color32::WHITE)).fill(ORANGE).min_size(vec2(150.0, 40.0));
                        if ui.add_enabled(can_play, play).clicked() {
                            *action = Some(Action::Play);
                        }
                        if ui.add(egui::Button::new("Close").min_size(vec2(90.0, 40.0))).clicked() {
                            *action = Some(Action::Close);
                        }
                    } else {
                        if ui.add(egui::Button::new(RichText::new("Back").strong()).fill(BLUE).min_size(vec2(110.0, 36.0))).clicked() {
                            *action = Some(Action::Back);
                        }
                        if ui.add(egui::Button::new("Close").min_size(vec2(90.0, 36.0))).clicked() {
                            *action = Some(Action::Close);
                        }
                    }
                });
            });
        });
    }

    fn stop_question(&self, ctx: &egui::Context, action: &mut Option<Action>) {
        egui::Window::new("Stop setup?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label("Setup is still working. What it did so far is kept, and running it again finishes the rest.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Stop setup").color(Color32::WHITE)).fill(Color32::from_rgb(190, 60, 60))).clicked() {
                        *action = Some(Action::Stop);
                    }
                    if ui.button("Keep going").clicked() {
                        *action = Some(Action::KeepGoing);
                    }
                });
            });
    }
}

impl eframe::App for Setup {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(receive) = &self.scan
            && let Ok(scan) = receive.try_recv()
        {
            self.scan = None;
            self.scanned(scan);
        }
        if let Some(receive) = &self.picking
            && let Ok((kind, path)) = receive.try_recv()
        {
            self.picking = None;
            self.picked(kind, path);
        }
        if self.work.as_ref().is_some_and(|work| work.progress.lock().unwrap().exit.is_some()) {
            self.finish(ctx);
        }
        if self.page == Page::Choose {
            let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|file| file.path.clone()).collect());
            if !dropped.is_empty() {
                self.dropped(dropped);
            }
        }
        // Closing while setup works asks first; the work stops with the window.
        if ctx.input(|i| i.viewport().close_requested()) && self.work.is_some() && !self.stopping {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.asking_stop = true;
            self.closing = true;
        }

        let mut action = None;
        egui::CentralPanel::default().frame(egui::Frame::none().fill(NAVY).inner_margin(Margin::same(22.0))).show(ctx, |ui| match self.page {
            Page::Choose => self.choose_page(ui, &mut action),
            Page::Working => self.working_page(ui, &mut action),
            Page::Done => self.done_page(ui, &mut action),
        });
        if self.asking_stop {
            self.stop_question(ctx, &mut action);
        }
        if let Some(action) = action {
            self.act(action, ctx, frame);
        }
        if self.work.is_some() {
            // The clock.
            ctx.request_repaint_after(Duration::from_millis(500));
        } else if self.scan.is_some() || self.picking.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The look
// ---------------------------------------------------------------------------------------------

fn style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = NAVY;
    visuals.window_fill = PANEL;
    visuals.window_stroke = Stroke::new(1.0_f32, HOVER);
    visuals.extreme_bg_color = FIELD;
    visuals.faint_bg_color = PANEL;
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = Color32::from_rgb(120, 172, 255);
    visuals.selection.bg_fill = BLUE;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    for (widget, fill) in [
        (&mut visuals.widgets.inactive, FIELD),
        (&mut visuals.widgets.hovered, HOVER),
        (&mut visuals.widgets.active, BLUE),
        (&mut visuals.widgets.open, HOVER),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.rounding = Rounding::same(5.0);
    }
    // An empty checkbox shows as a box, not a dot.
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, HOVER);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        use egui::FontId;
        style.text_styles.insert(TextStyle::Body, FontId::proportional(15.0));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(15.0));
        style.text_styles.insert(TextStyle::Heading, FontId::proportional(22.0));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(12.5));
        style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.0));
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(12.0, 5.0);
        style.spacing.interact_size.y = 26.0;
    });
}

/// A titled box on the page.
fn card(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(title.to_uppercase()).size(12.0).strong().color(ORANGE));
    ui.add_space(2.0);
    egui::Frame::none().fill(PANEL).rounding(Rounding::same(8.0)).inner_margin(Margin::symmetric(14.0, 10.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
    ui.add_space(12.0);
}

/// A line that starts with a mark in its colour.
fn status(ui: &mut egui::Ui, mark: &str, colour: Color32, text: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(mark).strong().color(colour));
        ui.add(egui::Label::new(RichText::new(text).color(if colour == GOOD { TEXT } else { colour })).wrap());
    });
}

/// A path, with a Change button at the end of its line.
fn path_row(ui: &mut egui::Ui, path: &str, mut change: impl FnMut()) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Change…").clicked() {
                change();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(path).strong()).truncate());
            });
        });
    });
}

/// What setup printed, in a box that can be opened.
fn log_view(ui: &mut egui::Ui, log: &[String], open: bool) {
    egui::CollapsingHeader::new(RichText::new("Details").color(DIM)).default_open(open).show(ui, |ui| {
        egui::Frame::none().fill(Color32::from_rgb(6, 13, 32)).rounding(Rounding::same(6.0)).inner_margin(Margin::same(8.0)).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(190.0).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                let start = log.len().saturating_sub(400);
                for line in &log[start..] {
                    ui.add(egui::Label::new(RichText::new(line).monospace().color(DIM)).wrap());
                }
            });
        });
    });
}

/// How long the work takes, as the line beside Install says it.
fn time_line(hd: bool) -> String {
    if hd { "About 15 minutes, and about 50 more for the HD pack.".into() } else { "About 15 minutes the first time.".into() }
}

/// A time as minutes and seconds (hours too, past one).
fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    if seconds >= 3600 { format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) } else { format!("{}:{:02}", seconds / 60, seconds % 60) }
}

/// A message with its first letter a capital, as the window shows it.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// Setup's work
// ---------------------------------------------------------------------------------------------

/// How many lines of what setup prints are kept, and how many of them from its start.
const LOG_LINES: usize = 100_000;
const LOG_START: usize = 2_000;

/// How far setup's work has got, from what it prints. Each stage (and each step of the build)
/// has a part of the bar, as long as it usually takes: a step that tells how far it is (copying
/// the game's files) moves the bar as it says, and the others fill their part as time goes, never
/// quite to its end, so that the bar does not stand still through a long build.
#[derive(Default)]
struct Progress {
    /// What was printed: all of it, or past `LOG_LINES` lines its start and its latest lines.
    log: Vec<String>,
    /// How many lines between those were left out.
    left_out: usize,
    stage: String,
    /// The bar as far as what was printed puts it.
    fraction: f32,
    /// The part of the bar the current stage or step fills, and how quickly (the time it takes to
    /// fill about two thirds of it), from when it began.
    part: (f32, f32),
    pace: f32,
    began: Option<Instant>,
    /// Whether the HD texture pack is built, which takes the longest.
    hd: bool,
    detail: String,
    error: Option<String>,
    root: Option<PathBuf>,
    exit: Option<bool>,
}

impl Progress {
    fn new(hd: bool) -> Progress {
        Progress { hd, ..Progress::default() }
    }

    /// The bar as shown: what was printed, and the time spent in the current part.
    fn shown(&self) -> f32 {
        let (from, to) = self.part;
        let filled = match self.began {
            Some(began) if self.pace > 0.0 => from + (to - from) * (1.0 - (-began.elapsed().as_secs_f32() / self.pace).exp()),
            _ => 0.0,
        };
        self.fraction.max(filled).min(1.0)
    }

    /// The bar's part from here to `to`, filled as time goes at `pace` (0: only as printed).
    fn begin(&mut self, from: f32, to: f32, pace: f32) {
        self.fraction = self.fraction.max(self.shown()).max(from);
        self.part = (self.fraction, to.max(self.fraction));
        self.pace = pace;
        self.began = (pace > 0.0).then(Instant::now);
    }

    fn line(&mut self, text: &str) {
        let line = text.trim_end();
        if line.trim().is_empty() {
            return;
        }
        if let Some(heading) = line.strip_prefix("== ") {
            let stage = match heading {
                "Installing what building needs" => {
                    self.begin(0.0, 0.12, 240.0);
                    "Installing what building needs"
                }
                "FaceShip Archipelago's source" => {
                    self.begin(0.12, 0.14, 3.0);
                    "Unpacking FaceShip Archipelago"
                }
                "The game's files" => {
                    self.begin(0.14, 0.25, 0.0);
                    "Copying the game's files"
                }
                "Building" => {
                    self.begin(0.25, 0.25, 0.0);
                    "Building"
                }
                "Done" => {
                    self.begin(1.0, 1.0, 0.0);
                    "Done"
                }
                other => other,
            };
            self.stage = stage.to_string();
        } else if let Some(rest) = line.strip_prefix("==> [")
            && let Some((_, what)) = rest.split_once("] ")
        {
            // The build's steps, by what they usually take.
            let now = self.fraction.max(self.shown());
            if what.starts_with("Recompiling") {
                self.begin(0.25, 0.30, 20.0);
            } else if what.starts_with("HD texture pack") {
                self.begin(0.30, 0.70, 1500.0);
            } else if what.starts_with("Building the launcher and the game") {
                self.begin(if self.hd { 0.70 } else { 0.30 }, if self.hd { 0.93 } else { 0.92 }, 240.0);
            } else if what.starts_with("Building the game and the launcher again") {
                self.begin(now, now + 0.04, 20.0);
            } else {
                self.begin(now, (now + 0.015).min(0.98), 10.0);
            }
            self.stage = what.to_string();
        } else if let Some(percent) = line.trim().strip_suffix('%').and_then(|n| n.trim().parse::<f32>().ok()) {
            let (from, to) = self.part;
            self.advance(from + (to - from) * percent / 100.0);
            self.detail = format!("{percent:.0}%");
            return;
        } else if let Some(error) = line.strip_prefix("error: ") {
            self.error = Some(error.to_string());
        } else if let Some(folder) = line.strip_prefix("Folder: ") {
            self.root = Some(PathBuf::from(folder));
        }
        self.detail = line.to_string();
        if self.log.len() >= LOG_LINES {
            // The start says what it does; the latest lines, what went wrong. The ones between
            // go, half the limit at a time, and a line says how many.
            let drained = self.log.drain(LOG_START..LOG_START + LOG_LINES / 2).count();
            self.left_out += drained - usize::from(self.left_out > 0);
            self.log.insert(LOG_START, format!("... {} lines left out ...", self.left_out));
        }
        self.log.push(line.to_string());
    }

    fn advance(&mut self, to: f32) {
        self.fraction = self.fraction.max(to.clamp(0.0, 1.0));
    }
}

/// Setup's work: this program again, run out of sight.
struct Work {
    progress: Arc<Mutex<Progress>>,
    started: Instant,
    pid: u32,
    /// Everything the work starts is in it: ended by Stop, and with this window.
    #[cfg(windows)]
    job: Option<job::Job>,
}

impl Work {
    fn start(mut command: Command, hd: bool, ctx: egui::Context) -> std::io::Result<Work> {
        #[cfg(windows)]
        let job = job::Job::new();
        let mut child = command.spawn()?;
        #[cfg(windows)]
        let job = job.filter(|job| job.add(&child));
        let progress = Arc::new(Mutex::new(Progress::new(hd)));
        let streams: Vec<Box<dyn Read + Send>> = [
            child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
            child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        .collect();
        let readers: Vec<_> = streams
            .into_iter()
            .map(|stream| {
                let (progress, ctx) = (progress.clone(), ctx.clone());
                std::thread::spawn(move || relay(stream, &progress, &ctx))
            })
            .collect();
        let pid = child.id();
        let waiting = progress.clone();
        std::thread::spawn(move || {
            let ok = child.wait().is_ok_and(|status| status.success());
            // What it printed last, before its end is told (a program it left running may hold
            // the output open: not waited for long).
            let until = Instant::now() + Duration::from_secs(2);
            while readers.iter().any(|reader| !reader.is_finished()) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            waiting.lock().unwrap().exit = Some(ok);
            ctx.request_repaint();
        });
        Ok(Work {
            progress,
            started: Instant::now(),
            pid,
            #[cfg(windows)]
            job,
        })
    }

    fn stop(&self) {
        #[cfg(windows)]
        match &self.job {
            Some(job) if job.stop() => {}
            // No job to end it all at once: the work and what it started, by Windows' taskkill.
            _ => {
                let _ = build::command("taskkill").args(["/T", "/F", "/PID", &self.pid.to_string()]).status();
            }
        }
        #[cfg(unix)]
        {
            let _ = Command::new("kill").args(["-TERM", &format!("-{}", self.pid)]).status();
        }
    }
}

/// Reads what the work prints, line by line (a line ends at a carriage return too: the
/// percentages), into its progress.
fn relay(mut stream: Box<dyn Read + Send>, progress: &Mutex<Progress>, ctx: &egui::Context) {
    let mut pending = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let n = match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let mut lines = Vec::new();
        for &byte in &buffer[..n] {
            if byte == b'\n' || byte == b'\r' {
                lines.push(String::from_utf8_lossy(&pending).into_owned());
                pending.clear();
            } else {
                pending.push(byte);
            }
        }
        if !lines.is_empty() {
            let mut progress = progress.lock().unwrap();
            for line in &lines {
                progress.line(line);
            }
            drop(progress);
            // At most ten times a second, however quickly the build prints.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
    if !pending.is_empty() {
        progress.lock().unwrap().line(&String::from_utf8_lossy(&pending));
    }
    ctx.request_repaint();
}

#[cfg(windows)]
mod job {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
    };

    /// A Windows job object that ends what is in it when it is closed.
    pub struct Job(HANDLE);

    impl Job {
        pub fn new() -> Option<Job> {
            // SAFETY: a new unnamed job, with default security; the limits are a plain struct of
            // the size given.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return None;
                }
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
                let job = Job(job);
                // A job that would not end its work with the window is no use.
                let set = SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), size);
                (set != 0).then_some(job)
            }
        }

        /// Puts the work in the job: false when it could not be.
        pub fn add(&self, child: &std::process::Child) -> bool {
            use std::os::windows::io::AsRawHandle;
            // SAFETY: both handles are open for as long as this call.
            unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) != 0 }
        }

        /// Ends everything in the job: false when it could not.
        pub fn stop(&self) -> bool {
            // SAFETY: the job's handle is open until it is dropped.
            unsafe { TerminateJobObject(self.0, 1) != 0 }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: closed once, here.
            unsafe { CloseHandle(self.0) };
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The system's file pickers
// ---------------------------------------------------------------------------------------------

#[cfg(any(windows, target_os = "macos"))]
fn pick_native(kind: Pick, start: Option<&Path>, frame: &eframe::Frame) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_parent(frame);
    if let Some(dir) = start.filter(|dir| dir.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    match kind {
        Pick::Image => dialog.set_title("Your disc image").add_filter("Disc images", setup::IMAGE_EXTENSIONS).add_filter("All files", &["*"]).pick_file(),
        Pick::GameFolder => dialog.set_title("Your extracted game folder").pick_folder(),
        Pick::Key => dialog.set_title("The Wii common key").pick_file(),
        Pick::Folder => dialog.set_title("Where FaceShip Archipelago goes").pick_folder(),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn linux_picker_found() -> bool {
    let path = std::env::var_os("PATH");
    ["zenity", "kdialog"].iter().any(|name| build::find_on_path(name, path.as_deref()).is_some())
}

/// The desktop's file picker: GNOME's zenity, else KDE's kdialog.
#[cfg(not(any(windows, target_os = "macos")))]
fn pick_linux(kind: Pick, start: Option<&Path>) -> Option<PathBuf> {
    let path = std::env::var_os("PATH");
    let start = start.filter(|dir| dir.is_dir()).map(Path::to_path_buf).or_else(|| std::env::var_os("HOME").map(PathBuf::from)).unwrap_or_else(|| PathBuf::from("/"));
    let folder = matches!(kind, Pick::GameFolder | Pick::Folder);
    let title = match kind {
        Pick::Image => "Your disc image",
        Pick::GameFolder => "Your extracted game folder",
        Pick::Key => "The Wii common key",
        Pick::Folder => "Where FaceShip Archipelago goes",
    };
    let patterns: Vec<String> = setup::IMAGE_EXTENSIONS.iter().flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_ascii_uppercase())]).collect();
    let mut command = if build::find_on_path("zenity", path.as_deref()).is_some() {
        let mut zenity = Command::new("zenity");
        zenity.args(["--file-selection", &format!("--title={title}")]);
        zenity.arg(format!("--filename={}/", start.display()));
        if folder {
            zenity.arg("--directory");
        }
        if kind == Pick::Image {
            zenity.arg(format!("--file-filter=Disc images | {}", patterns.join(" "))).arg("--file-filter=All files | *");
        }
        zenity
    } else {
        let mut kdialog = Command::new("kdialog");
        kdialog.args(["--title", title]);
        if folder {
            kdialog.arg("--getexistingdirectory").arg(&start);
        } else {
            kdialog.arg("--getopenfilename").arg(&start);
            if kind == Pick::Image {
                kdialog.arg(format!("{}|Disc images", patterns.join(" ")));
            }
        }
        kdialog
    };
    let out = command.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim_end_matches(['\n', '\r']).to_string();
    (out.status.success() && !text.is_empty()).then(|| PathBuf::from(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_star_is_a_picture() {
        let (rgba, width, height) = decode_png(STAR).expect("the star decodes");
        assert_eq!((width, height), (256, 256));
        assert_eq!(rgba.len(), 256 * 256 * 4);
    }

    #[test]
    fn progress_follows_what_setup_prints() {
        let mut progress = Progress::default();
        progress.line("Folder: /home/a/Starship");
        assert_eq!(progress.root.as_deref(), Some(Path::new("/home/a/Starship")));
        progress.line("== The game's files");
        assert_eq!(progress.stage, "Copying the game's files");
        progress.line("  50%");
        assert!((progress.shown() - (0.14 + 0.11 * 0.5)).abs() < 1e-4);
        progress.line("== Building");
        progress.line("==> [1/5] Recompiling the game's code (game/code)");
        progress.line("==> [2/5] Building the launcher and the game (target/release, game/target/release)");
        assert_eq!(progress.stage, "Building the launcher and the game (target/release, game/target/release)");
        assert!(progress.shown() >= 0.30 && progress.shown() < 0.92);
        // A part fills as time goes, never past its end.
        progress.began = Some(Instant::now() - Duration::from_secs(100_000));
        assert!((progress.shown() - 0.92).abs() < 1e-3);
        // A stage never takes the bar back.
        progress.line("== FaceShip Archipelago's source");
        assert!(progress.shown() > 0.9);
        progress.line("error: the build failed");
        assert_eq!(progress.error.as_deref(), Some("the build failed"));
        assert!(!progress.log.iter().any(|line| line.ends_with('%')));
    }

    #[test]
    fn a_long_log_keeps_its_start_and_its_end() {
        let mut progress = Progress::new(false);
        let total = LOG_LINES * 2 + 7;
        for n in 0..total {
            progress.line(&format!("line {n}"));
        }
        assert!(progress.log.len() <= LOG_LINES);
        assert_eq!(progress.log[0], "line 0");
        assert_eq!(progress.log[LOG_START - 1], format!("line {}", LOG_START - 1));
        assert_eq!(progress.log.last().unwrap(), &format!("line {}", total - 1));
        // Every line is either kept or counted as left out, once.
        let kept = progress.log.len() - 1;
        assert_eq!(kept + progress.left_out, total);
        assert_eq!(progress.log[LOG_START], format!("... {} lines left out ...", progress.left_out));
        let first_after = format!("line {}", LOG_START + progress.left_out);
        assert_eq!(progress.log[LOG_START + 1], first_after);
    }

    #[test]
    fn times_and_messages_read_well() {
        assert_eq!(clock(Duration::from_secs(75)), "1:15");
        assert_eq!(clock(Duration::from_secs(3725)), "1:02:05");
        assert_eq!(capital("the key"), "The key");
        assert_eq!(capital(""), "");
    }
}
