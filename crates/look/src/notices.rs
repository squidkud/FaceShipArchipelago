//! Notices over the game's picture: what the multiworld tells the player (an item sent or
//! received, an item the server's console gave) and the small "Saving..." of the game's save.
//!
//! The game puts them up with [`push`] from its own thread; the settings menu's screen, which
//! is the one place the host draws the game's lettering and boxes over the picture, takes them
//! with [`take`] and draws them with [`draw`] while the menu itself is closed. They are drawn in
//! the game's talk balloon, at the top of the picture (the game's counters are in its corners);
//! the saving note is only lettering, at the bottom left, and the game goes on while it is up.

use crate::ui::theme::{Face, Ink, Pic};
use crate::ui::widgets::TEXT;
use crate::ui::{Cx, color, fade};
use egui::{Align2, Color32, Id, Order, pos2, vec2};
use sb4_settings::Language;
use std::sync::Mutex;

/// What a notice is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A location of this slot was checked: its item goes to another player (or comes back to this one).
    Sent,
    /// An item came in for this slot.
    Received,
    /// An item the server's console gave.
    Cheat,
    /// The game is being saved.
    Saving,
    /// Something the multiworld says to the player (the connection).
    Info,
}

impl Kind {
    /// How long it stays up, in seconds.
    pub fn seconds(self) -> f64 {
        match self {
            Kind::Saving => 3.0,
            Kind::Info => 3.5,
            _ => 4.5,
        }
    }

    /// The word that heads it.
    pub fn label(self, language: Language) -> &'static str {
        match (self, language) {
            (Kind::Sent, Language::French) => "Envoyé",
            (Kind::Sent, Language::Spanish) => "Enviado",
            (Kind::Sent, _) => "Sent",
            (Kind::Received, Language::French) => "Reçu",
            (Kind::Received, Language::Spanish) => "Recibido",
            (Kind::Received, _) => "Received",
            (Kind::Cheat, Language::French) => "Console de triche",
            (Kind::Cheat, Language::Spanish) => "Consola de trucos",
            (Kind::Cheat, _) => "Cheat console",
            (Kind::Info, _) => "Archipelago",
            (Kind::Saving, Language::French) => "Sauvegarde...",
            (Kind::Saving, Language::Spanish) => "Guardando...",
            (Kind::Saving, _) => "Saving...",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: Kind,
    /// The line under the heading (empty for the saving note, which is its heading alone).
    pub text: String,
    /// The item whose picture comes with it (empty: the Archipelago logo).
    pub icon: String,
}

/// Most notices waiting to be taken: past this the oldest are let go.
const MOST_WAITING: usize = 32;
/// Most notices on the screen at once (the saving note is one more).
pub const MOST_SHOWN: usize = 4;

static QUEUE: Mutex<Vec<Notice>> = Mutex::new(Vec::new());

/// Puts a notice up (from any thread).
pub fn push(kind: Kind, text: impl Into<String>) {
    push_item(kind, text, "");
}

/// Puts a notice up with the picture of an item (from any thread).
pub fn push_item(kind: Kind, text: impl Into<String>, icon: impl Into<String>) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    queue.push(Notice { kind, text: text.into(), icon: icon.into() });
    if queue.len() > MOST_WAITING {
        queue.remove(0);
    }
}

/// What was put up since the last call.
pub fn take() -> Vec<Notice> {
    std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The picture that comes with an item: the game's own where there is one, the Archipelago logo for the rest.
fn draw_icon(ctx: &egui::Context, cx: &Cx, painter: &egui::Painter, rect: egui::Rect, name: &str, alpha: f32) {
    let tint = fade(Color32::WHITE, alpha);
    let whole = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if name.starts_with("Comet Medal") && cx.theme.pic(painter, Pic::CometMedal, rect, tint, false).is_some() {
        return;
    }
    let texture = if name.starts_with("Comet Medal") {
        None
    } else if name.ends_with("Star Bits") {
        crate::shop_hud::picture(ctx, "star_bit", include_bytes!("../assets/shop/star_bit.png"))
    } else if let Some(t) = crate::tracker_hud::item_picture(ctx, name) {
        Some(t)
    } else {
        let glyph = match name {
            "Power Star" => Some('7'),
            "Green Star" => Some('O'),
            "Yoshi" => Some('i'),
            _ => None,
        };
        if let Some(g) = glyph {
            if cx.theme.icon(painter, g, rect, tint).is_some() {
                return;
            }
        }
        crate::shop_hud::picture(ctx, "archipelago", include_bytes!("../assets/shop/archipelago.png"))
    };
    if let Some(t) = texture {
        painter.image(t.id(), rect, whole, tint);
    }
}

/// Draws `shown`, each with the time (the screen's clock) it began to be shown: the saving note low at the left, the others as
/// plates of the green-blue of Galaxy 2 in the lower right (one at a time: the host lets the next come when the one before is gone),
/// each rising from the bottom edge and sinking back, with the picture of its item.
pub fn draw(ctx: &egui::Context, cx: &Cx, shown: &[(Notice, f64)]) {
    let screen = ctx.screen_rect();
    let s = cx.s;
    let language = cx.theme.language();
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("ap_notices")));
    let mut bottom = screen.bottom() - 30.0 * s;
    for (notice, began) in shown.iter().rev() {
        let age = (cx.time - began) as f32;
        let life = notice.kind.seconds() as f32;
        let alpha = ((age / 0.2).min((life - age) / 0.3)).clamp(0.0, 1.0);
        if alpha <= 0.0 {
            continue;
        }
        if notice.kind == Kind::Saving {
            // Lettering alone, low at the left, over the picture.
            let ink = Ink::gradient(fade(Color32::WHITE, alpha), fade(Color32::from_rgb(214, 224, 255), alpha))
                .outlined(fade(color::INK, alpha), 1.4 * s)
                .shadowed(fade(Color32::from_black_alpha(110), alpha));
            cx.theme.text_ink(&painter, Face::Body, pos2(screen.left() + 28.0 * s, screen.bottom() - 26.0 * s), Align2::LEFT_BOTTOM, notice.kind.label(language), TEXT * s, ink);
            continue;
        }
        let size = TEXT * 0.62 * s;
        let small = TEXT * 0.44 * s;
        let icon = 42.0 * s;
        let most = (screen.width() * 0.32).max(240.0 * s);
        let text_room = most - icon - 44.0 * s;
        let lines = cx.theme.wrap(Face::Body, &notice.text, size, text_room);
        let widest = lines.iter().map(|l| cx.theme.measure(Face::Body, l, size)).fold(cx.theme.measure(Face::Body, "Archipelago", small), f32::max);
        let line = 22.0 * s;
        let height = (small + line * lines.len() as f32 + 22.0 * s).max(icon + 22.0 * s);
        let width = (widest + icon + 48.0 * s).min(most);
        // Up from the bottom edge, and down the same way.
        let slide = (1.0 - (age / 0.3).min(1.0)).powi(2) + (1.0 - ((life - age) / 0.3).min(1.0)).powi(2);
        let top = bottom - height + slide.min(1.0) * (height + 60.0 * s);
        let right = screen.right() - 24.0 * s;
        let rect = egui::Rect::from_min_max(pos2(right - width, top), pos2(right, top + height));
        let round = 14.0 * s;
        painter.rect_filled(rect, round, fade(Color32::from_rgb(0x17, 0xbe, 0xad), alpha * 0.96));
        draw_icon(ctx, cx, &painter, egui::Rect::from_center_size(pos2(rect.left() + 14.0 * s + icon / 2.0, rect.center().y), vec2(icon, icon)), &notice.icon, alpha);
        let left = rect.left() + 24.0 * s + icon;
        let top_text = rect.center().y - (small + line * lines.len() as f32) / 2.0;
        let yellow = Ink::plain(fade(Color32::from_rgb(255, 255, 70), alpha)).outlined(fade(Color32::from_rgb(10, 80, 72), alpha), 1.2 * s);
        cx.theme.text_ink(&painter, Face::Body, pos2(left, top_text), Align2::LEFT_TOP, "Archipelago", small, yellow);
        for (i, text) in lines.iter().enumerate() {
            let at = pos2(left, top_text + small + 2.0 * s + line * i as f32);
            let ink = Ink::plain(fade(Color32::WHITE, alpha)).outlined(fade(Color32::from_rgb(10, 80, 72), alpha), 1.2 * s).shadowed(fade(Color32::from_black_alpha(90), alpha));
            let drawn = cx.theme.text_ink(&painter, Face::Body, at, Align2::LEFT_TOP, text, size, ink);
            cx.theme.check_room(text, drawn, rect.shrink2(vec2(4.0 * s, 0.0)));
        }
        bottom = top - 10.0 * s;
    }
}
