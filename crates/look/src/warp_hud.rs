//! The warp board (F9, with `warp_menu = true`): a tab for each world, a plate for each galaxy and a numbered disc for each of its stars;
//! a click on a disc closes the board and takes Mario to that star of that galaxy. B or Escape close it, left and right change the world.

use crate::shop_hud::{FADE_IN, FADE_LEAVE, FADE_OUT, backdrop, sb4_text_snap, smooth};
use crate::tracker_hud::{back_button, fade, paint_hand};
use crate::ui::theme::{Face, Ink};
use crate::ui::{Cx, NavInput};
use crate::warp;
use egui::{Align2, Color32, Id, Order, Pos2, Rect, Stroke, pos2, vec2};

const PANEL_RING: Color32 = Color32::from_rgb(108, 140, 224);
const ROW_FILL: Color32 = Color32::from_rgb(40, 44, 176);
const ROW_RING: Color32 = Color32::from_rgb(120, 128, 240);
const SUB: Color32 = Color32::from_rgb(210, 220, 255);

/// Draws the board; returns whether it is to close (same rules as the tracker's board).
pub fn draw(ctx: &egui::Context, cx: &Cx, keys: NavInput, pad_pointer: Option<Pos2>, since: f32, leaving: Option<f32>) -> bool {
    sb4_text_snap(ctx, true);
    let close = draw_board(ctx, cx, keys, pad_pointer, since, leaving);
    sb4_text_snap(ctx, false);
    close
}

fn draw_board(ctx: &egui::Context, cx: &Cx, keys: NavInput, pad_pointer: Option<Pos2>, since: f32, leaving: Option<f32>) -> bool {
    let keys = if leaving.is_some() { NavInput::default() } else { keys };
    let mut close = keys.back;
    let screen = ctx.screen_rect();
    let cover = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("ap_warp_cover")));
    if since < FADE_OUT {
        cover.rect_filled(screen, 0.0, Color32::from_black_alpha((smooth(since / FADE_OUT) * 255.0) as u8));
        return false;
    }
    let theme = cx.theme;
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::new("ap_warp_board")));
    let k = (screen.height() / 1080.0).min(screen.width() / 1920.0);
    let origin = screen.center() - vec2(960.0, 540.0) * k;
    let at = |x: f32, y: f32| (origin + vec2(x, y) * k).round();
    let area_of = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    backdrop(&painter, screen, cx.time, k);
    let panel = area_of(40.0, 40.0, 1880.0, 960.0);
    painter.rect(panel, 30.0 * k, Color32::from_rgba_unmultiplied(14, 22, 74, 246), Stroke::new(9.0 * k, PANEL_RING));
    let white = Ink::plain(Color32::WHITE);
    let sub = Ink::plain(SUB);
    let title_ink = Ink::plain(Color32::WHITE).outlined(Color32::from_rgb(10, 12, 50), 2.0 / ctx.pixels_per_point()).shadowed(Color32::from_black_alpha(110));
    theme.text_ink(&painter, Face::Title, at(110.0, 128.0), Align2::LEFT_CENTER, "Warp", (50.0 * k).round(), title_ink);
    theme.text_ink(&painter, Face::Body, at(1838.0, 126.0), Align2::RIGHT_CENTER, "Pick a star to go there", (30.0 * k).round(), sub.clone());

    let (mouse, clicked) = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed()));
    let pointer = pad_pointer.or(mouse);
    let worlds = warp::worlds();
    if worlds.is_empty() {
        back_button(&painter, theme, k, &at, pointer, clicked, &mut close);
        paint_hand(ctx, cx, pad_pointer);
        fade(&cover, screen, since, leaving);
        return close;
    }

    // Tabs.
    let count = worlds.len();
    let mut tab = warp::tab().min(count - 1);
    if keys.left {
        tab = (tab + count - 1) % count;
    }
    if keys.right {
        tab = (tab + 1) % count;
    }
    let tab_gap = 22.0 * k;
    let tab_w = (1756.0 * k - tab_gap * (count as f32 - 1.0)) / count as f32;
    for (i, world) in worlds.iter().enumerate() {
        let x0 = at(82.0, 0.0).x + (tab_w + tab_gap) * i as f32;
        let rect = Rect::from_min_size(pos2(x0, at(0.0, 202.0).y), vec2(tab_w, 62.0 * k));
        let hot = pointer.is_some_and(|m| rect.contains(m));
        if clicked && hot && i != tab {
            tab = i;
            cx.sfx(crate::ui::Sfx::Hover);
        }
        let on = i == tab;
        let (fill, ring, ink) = if on {
            (Color32::from_rgb(236, 248, 255), Color32::from_rgb(120, 220, 255), Ink::plain(Color32::from_rgb(40, 70, 150)))
        } else if hot {
            (Color32::from_rgb(120, 140, 215), Color32::from_rgb(190, 205, 250), Ink::plain(Color32::WHITE))
        } else {
            (Color32::from_rgb(86, 104, 190), Color32::from_rgb(140, 156, 226), Ink::plain(Color32::from_rgb(214, 224, 255)))
        };
        painter.rect(rect, rect.height() * 0.5, fill, Stroke::new(4.0 * k, ring));
        theme.text_ink(&painter, Face::Body, rect.center(), Align2::CENTER_CENTER, &theme.fit(Face::Body, &world.name, (28.0 * k).round(), tab_w - 24.0 * k), (28.0 * k).round(), ink);
    }
    if tab != warp::tab().min(count - 1) {
        cx.sfx(crate::ui::Sfx::Hover);
    }
    warp::set_tab(tab);

    // The galaxies of the world chosen: a plate for each, a numbered disc for each of its stars.
    let mut chosen: Option<(String, u32)> = None;
    let mut pointed: Option<String> = None;
    if let Some(world) = worlds.get(tab) {
        let two = world.galaxies.len() > 5;
        let columns = if two { 2 } else { 1 };
        let rows = world.galaxies.len().div_ceil(columns).max(1);
        let (cell_w, cell_h, pitch) = if two { (864.0, 66.0, 86.0) } else { (1756.0, 84.0, 100.0) };
        let (name_px, disc) = if two { (26.0, 48.0) } else { (31.0, 62.0) };
        for (i, galaxy) in world.galaxies.iter().enumerate() {
            let (col, row) = (i / rows, i % rows);
            let x0 = 82.0 + (cell_w + 28.0) * col as f32;
            let y0 = 296.0 + pitch * row as f32;
            let rect = area_of(x0, y0, x0 + cell_w, y0 + cell_h);
            painter.rect(rect, 24.0 * k, ROW_FILL, Stroke::new(4.0 * k, ROW_RING));
            let name_room = if two { cell_w * 0.40 } else { cell_w * 0.36 } * k;
            let name = theme.fit(Face::Body, &galaxy.name, (name_px * k).round(), name_room);
            theme.text_ink(&painter, Face::Body, pos2(rect.left() + 26.0 * k, rect.center().y), Align2::LEFT_CENTER, &name, (name_px * k).round(), white.clone());
            let step = (disc + 14.0) * k;
            let first = rect.left() + name_room + 40.0 * k + disc * 0.5 * k;
            for n in 1..=galaxy.scenarios {
                let c = pos2(first + step * (n - 1) as f32, rect.center().y);
                let spot = Rect::from_center_size(c, vec2(step, cell_h * k));
                let hot = pointer.is_some_and(|m| spot.contains(m));
                if hot {
                    pointed = Some(format!("{} - star {n}", galaxy.name));
                    if clicked {
                        chosen = Some((galaxy.internal.clone(), n));
                    }
                }
                let (fill, ring) = if hot { (Color32::from_rgb(255, 232, 120), Color32::WHITE) } else { (Color32::from_rgb(236, 248, 255), Color32::from_rgb(120, 220, 255)) };
                painter.circle_filled(c, disc * 0.5 * k, fill);
                painter.circle_stroke(c, disc * 0.5 * k, Stroke::new(3.0 * k, ring));
                theme.text_ink(&painter, Face::Body, c, Align2::CENTER_CENTER, &n.to_string(), (disc * 0.55 * k).round(), Ink::plain(Color32::from_rgb(40, 70, 150)));
            }
        }
    }
    let line = pointed.unwrap_or_else(|| "Point at a number and click".to_string());
    theme.text_ink(&painter, Face::Body, at(82.0, 920.0), Align2::LEFT_CENTER, &line, (28.0 * k).round(), sub);

    if let Some((stage, scenario)) = chosen {
        warp::choose(&stage, scenario);
        close = true;
    }
    back_button(&painter, theme, k, &at, pointer, clicked, &mut close);
    paint_hand(ctx, cx, pad_pointer);
    if close && leaving.is_none() {
        cx.sfx(crate::ui::Sfx::Back);
    }
    fade(&cover, screen, since, leaving);
    close
}

#[allow(dead_code)]
const _FADES: (f32, f32) = (FADE_IN, FADE_LEAVE);
