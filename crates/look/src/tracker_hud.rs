//! The Archipelago tracker's board (pause menu's Tracker button): the game holds still and a night-sky board, in the style of the
//! Luma shop, shows a tab for each world, under the tab chosen a plate for each galaxy with a picture for each of its stars (bright: done;
//! pale: the logic lets the player do it now; black: something is missing), then the counters and the items received so far.
//! Left and right (LB / RB, or a click on a tab) change the world; B or Escape close it. A shut world's tab is dimmed.

use crate::shop_hud::{FADE_IN, FADE_LEAVE, FADE_OUT, backdrop, draw_picture, picture, sb4_text_snap, smooth};
use crate::tracker::{self, Mark};
use crate::ui::theme::{Face, Ink, Pic};
use crate::ui::{Cx, NavInput};
use egui::{Align2, Color32, Id, Order, Pos2, Rect, Stroke, pos2, vec2};

const PANEL_RING: Color32 = Color32::from_rgb(108, 140, 224);
const ROW_FILL: Color32 = Color32::from_rgb(40, 44, 176);
const ROW_RING: Color32 = Color32::from_rgb(120, 128, 240);
const SUB: Color32 = Color32::from_rgb(210, 220, 255);

/// The glyph of the game's picture font for a star: a Power Star, a Green Star, a black silhouette while it cannot be done.
fn star_glyph(mark: Mark, green: bool) -> char {
    match (mark, green) {
        (Mark::Locked, true) => 'p',
        (Mark::Locked, false) => 'n',
        (_, true) => 'O',
        (_, false) => '7',
    }
}

fn star_tint(mark: Mark) -> Color32 {
    match mark {
        Mark::Done => Color32::WHITE,
        Mark::Doable => Color32::from_rgba_unmultiplied(255, 255, 255, 120),
        Mark::Locked => Color32::from_rgba_unmultiplied(255, 255, 255, 235),
    }
}

/// The picture of an item where the game's font has one (Yoshi, the Rainbow Star is ours below).
fn item_glyph(name: &str) -> Option<char> {
    match name {
        "Yoshi" => Some('i'),
        _ => None,
    }
}

/// The pictures of the forms, kept in the binary.
pub(crate) fn item_picture(ctx: &egui::Context, name: &str) -> Option<egui::TextureHandle> {
    macro_rules! pic {
        ($slug:literal) => {
            picture(ctx, $slug, include_bytes!(concat!("../assets/tracker/", $slug, ".png")))
        };
    }
    match name {
        "Bee Mushroom" => pic!("bee-mushroom"),
        "Boo Mushroom" => pic!("boo-mushroom"),
        "Spring Mushroom" => pic!("spring-mushroom"),
        "Fire Flower" => pic!("fire-flower"),
        "Rock Mushroom" => pic!("rock-mushroom"),
        "Cloud Flower" => pic!("cloud-flower"),
        "Rainbow Star" => pic!("rainbow-star"),
        "Dash Pepper" => pic!("dash-pepper"),
        "Blimp Fruit" => pic!("blimp-fruit"),
        "Bulb Berry" => pic!("bulb-berry"),
        "Spin Drill" => pic!("spin-drill"),
        _ => None,
    }
}

/// Draws the board; returns whether it is to close.
/// `since` is how long ago it opened (the game goes dark, then the board comes out of the dark); `leaving` how long ago it was asked to
/// close (the board goes dark before it does).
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
    let cover = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("ap_tracker_cover")));
    if since < FADE_OUT {
        cover.rect_filled(screen, 0.0, Color32::from_black_alpha((smooth(since / FADE_OUT) * 255.0) as u8));
        return false;
    }
    let theme = cx.theme;
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::new("ap_tracker_board")));
    // Everything is laid out for a 1920 x 1080 screen, and scaled.
    let k = (screen.height() / 1080.0).min(screen.width() / 1920.0);
    let origin = screen.center() - vec2(960.0, 540.0) * k;
    let at = |x: f32, y: f32| (origin + vec2(x, y) * k).round();
    let area_of = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    backdrop(&painter, screen, cx.time, k);
    let panel = area_of(40.0, 40.0, 1880.0, 960.0);
    painter.rect(panel, 30.0 * k, Color32::from_rgba_unmultiplied(14, 22, 74, 246), Stroke::new(9.0 * k, PANEL_RING));
    let white = Ink::plain(Color32::WHITE);
    let gold = Ink::gradient(Color32::from_rgb(255, 244, 176), Color32::from_rgb(255, 192, 56));
    let title_ink = Ink::plain(Color32::WHITE).outlined(Color32::from_rgb(10, 12, 50), 2.0 / ctx.pixels_per_point()).shadowed(Color32::from_black_alpha(110));
    let sub = Ink::plain(SUB);
    let dim = Ink::plain(Color32::from_rgb(150, 160, 205));
    let logo = picture(ctx, "archipelago", include_bytes!("../assets/shop/archipelago.png"));
    if let Some(logo) = &logo {
        draw_picture(&painter, logo, Rect::from_center_size(at(125.0, 126.0), vec2(96.0, 96.0) * k));
    }
    theme.text_ink(&painter, Face::Title, at(190.0, 128.0), Align2::LEFT_CENTER, "Tracker", (50.0 * k).round(), title_ink);

    let (mouse, clicked) = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed()));
    let pointer = pad_pointer.or(mouse);
    let Some(data) = tracker::get() else {
        theme.text_ink(&painter, Face::Body, panel.center(), Align2::CENTER_CENTER, "Not connected to the multiworld yet", (32.0 * k).round(), sub);
        back_button(&painter, theme, k, &at, pointer, clicked, &mut close);
        paint_hand(ctx, cx, pad_pointer);
        fade(&cover, screen, since, leaving);
        return close;
    };

    // Counters: the locations checked, with a bar.
    let percent = if data.total == 0 { 0.0 } else { data.done as f32 / data.total as f32 };
    theme.text_ink(&painter, Face::Body, at(1335.0, 126.0), Align2::RIGHT_CENTER, &format!("{} / {}", data.done, data.total), (34.0 * k).round(), white.clone());
    let bar = area_of(1363.0, 114.0, 1743.0, 140.0);
    painter.rect_filled(bar, bar.height() * 0.5, Color32::from_rgb(20, 24, 80));
    let filled = Rect::from_min_size(bar.min, vec2((bar.width() * percent).max(bar.height()), bar.height()));
    painter.rect_filled(filled, bar.height() * 0.5, Color32::from_rgb(244, 208, 96));
    theme.text_ink(&painter, Face::Body, at(1838.0, 126.0), Align2::RIGHT_CENTER, &format!("{}%", (percent * 100.0).floor() as u32), (32.0 * k).round(), gold.clone());

    // Tabs.
    let count = data.worlds.len().max(1);
    let mut tab = tracker::tab().min(count - 1);
    if keys.left {
        tab = (tab + count - 1) % count;
    }
    if keys.right {
        tab = (tab + 1) % count;
    }
    let tab_gap = 22.0 * k;
    let tab_w = (1756.0 * k - tab_gap * (count as f32 - 1.0)) / count as f32;
    for (i, world) in data.worlds.iter().enumerate() {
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
            (Color32::from_rgb(86, 104, 190), Color32::from_rgb(140, 156, 226), if world.open { Ink::plain(Color32::from_rgb(214, 224, 255)) } else { Ink::plain(Color32::from_rgb(150, 160, 205)) })
        };
        painter.rect(rect, rect.height() * 0.5, fill, Stroke::new(4.0 * k, ring));
        theme.text_ink(&painter, Face::Body, rect.center(), Align2::CENTER_CENTER, &theme.fit(Face::Body, &world.name, (28.0 * k).round(), tab_w - 24.0 * k), (28.0 * k).round(), ink);
    }
    if tab != tracker::tab().min(count - 1) {
        cx.sfx(crate::ui::Sfx::Hover);
    }
    tracker::set_tab(tab);

    // The galaxies of the world chosen.
    let mut pointed: Option<String> = None;
    if let Some(world) = data.worlds.get(tab) {
        if !world.open {
            theme.text_ink(&painter, Face::Title, at(960.0, 380.0), Align2::CENTER_CENTER, "???", (96.0 * k).round(), dim.clone());
            let need = if world.needs.is_empty() { format!("{} is shut", world.name) } else { format!("Needs {}", world.needs) };
            theme.text_ink(&painter, Face::Body, at(960.0, 480.0), Align2::CENTER_CENTER, &need, (34.0 * k).round(), sub.clone());
        } else {
            let two = world.galaxies.len() > 5;
            let columns = if two { 2 } else { 1 };
            let rows = world.galaxies.len().div_ceil(columns).max(1);
            let (cell_w, cell_h, pitch) = if two { (864.0, 66.0, 86.0) } else { (1756.0, 84.0, 100.0) };
            let (name_px, icon_px) = if two { (26.0, 46.0) } else { (31.0, 62.0) };
            for (i, galaxy) in world.galaxies.iter().enumerate() {
                let (col, row) = (i / rows, i % rows);
                let x0 = 82.0 + (cell_w + 28.0) * col as f32;
                let y0 = 296.0 + pitch * row as f32;
                let rect = area_of(x0, y0, x0 + cell_w, y0 + cell_h);
                painter.rect(rect, 24.0 * k, ROW_FILL, Stroke::new(4.0 * k, ROW_RING));
                let done = galaxy.stars.iter().filter(|s| !s.medal && s.mark == Mark::Done).count();
                let n = galaxy.stars.iter().filter(|s| !s.medal).count();
                let counter = format!("{done} / {n}");
                let counter_ink = if done == n { gold.clone() } else { white.clone() };
                let drawn = theme.text_ink(&painter, Face::Body, pos2(rect.right() - 26.0 * k, rect.center().y), Align2::RIGHT_CENTER, &counter, (name_px * 0.9 * k).round(), counter_ink);
                let name_room = if two { cell_w * 0.40 } else { cell_w * 0.36 } * k;
                let name = theme.fit(Face::Body, &galaxy.name, (name_px * k).round(), name_room);
                theme.text_ink(&painter, Face::Body, pos2(rect.left() + 26.0 * k, rect.center().y), Align2::LEFT_CENTER, &name, (name_px * k).round(), white.clone());
                // Up to six stars and the medal: the pictures come a little closer when there are seven.
                let step = (icon_px + 14.0) * k * (6.0 / galaxy.stars.len().max(6) as f32).max(0.85);
                let first = rect.left() + name_room + 40.0 * k + icon_px * 0.5 * k;
                let _ = drawn;
                for (j, st) in galaxy.stars.iter().enumerate() {
                    let c = pos2(first + step * j as f32, rect.center().y);
                    let cell = Rect::from_center_size(c, vec2(step, cell_h * k));
                    let hot = pointer.is_some_and(|m| cell.contains(m));
                    if hot {
                        painter.rect_filled(Rect::from_center_size(c, vec2(icon_px + 8.0, icon_px + 8.0) * k), 10.0 * k, Color32::from_white_alpha(46));
                        let kind = if st.green { " (Green Star)" } else { "" };
                        let title = if st.medal { format!("{} - Comet Medal", galaxy.name) } else { format!("{} - Star {}{}", galaxy.name, j + 1, kind) };
                        let what = match st.mark {
                            Mark::Done => "done".to_string(),
                            Mark::Doable if st.needs.is_empty() => "can be done now".to_string(),
                            Mark::Doable => format!("can be done now: {}", st.needs.join(", ")),
                            Mark::Locked if st.needs.is_empty() => "not doable yet".to_string(),
                            Mark::Locked => format!("needs {}", st.needs.join(", ")),
                        };
                        pointed = Some(format!("{title}: {what}"));
                    }
                    if st.medal {
                        // The Comet Medal: the game's own picture, whole when done, faint when it can be taken, dark when not.
                        let tint = match st.mark {
                            Mark::Done => Color32::WHITE,
                            Mark::Doable => Color32::from_rgba_unmultiplied(255, 255, 255, 120),
                            Mark::Locked => Color32::from_rgba_unmultiplied(70, 70, 80, 150),
                        };
                        let rect = Rect::from_center_size(c, vec2(icon_px, icon_px) * k);
                        let _ = theme.pic(&painter, Pic::CometMedal, rect, tint, false);
                        continue;
                    }
                    let tint = star_tint(st.mark);
                    let _ = theme.icon(&painter, star_glyph(st.mark, st.green), Rect::from_center_size(c, vec2(icon_px, icon_px) * k), tint);
                }
            }
        }
    }

    // Totals.
    let totals_y = 806.0;
    let _ = theme.icon(&painter, '7', Rect::from_center_size(at(110.0, totals_y), vec2(56.0, 56.0) * k), Color32::WHITE);
    theme.text_ink(&painter, Face::Body, at(156.0, totals_y), Align2::LEFT_CENTER, &format!("Stars {}", data.stars), (32.0 * k).round(), white.clone());
    let _ = theme.icon(&painter, 'O', Rect::from_center_size(at(480.0, totals_y), vec2(56.0, 56.0) * k), Color32::WHITE);
    theme.text_ink(&painter, Face::Body, at(526.0, totals_y), Align2::LEFT_CENTER, &format!("Green Stars {}", data.green), (32.0 * k).round(), white.clone());

    // Items.
    let items_y = 886.0;
    theme.text_ink(&painter, Face::Body, at(82.0, items_y), Align2::LEFT_CENTER, "Items:", (32.0 * k).round(), white.clone());
    let mut x = 198.0;
    for (name, got) in &data.items {
        let c = at(x + 32.0, items_y);
        let rect = Rect::from_center_size(c, vec2(66.0, 66.0) * k);
        let alpha = if *got { 255 } else { 70 };
        let tint = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
        let texture = item_picture(ctx, name);
        match item_glyph(name) {
            _ if texture.is_some() => {
                if let Some(t) = &texture {
                    painter.image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
                }
            }
            Some(g) if theme.icon(&painter, g, rect, tint).is_some() => {}
            _ => {
                // No picture for it: a round tag with the initials.
                let fill = if *got { Color32::from_rgb(244, 204, 80) } else { Color32::from_rgba_unmultiplied(20, 30, 100, 200) };
                painter.circle(c, 30.0 * k, fill, Stroke::new(3.0 * k, if *got { Color32::from_rgb(255, 244, 176) } else { ROW_RING }));
                let initials: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(3).collect();
                let ink = if *got { Ink::plain(Color32::from_rgb(70, 40, 10)) } else { dim.clone() };
                theme.text_ink(&painter, Face::Body, c, Align2::CENTER_CENTER, &initials, (24.0 * k).round(), ink);
            }
        }
        if pointer.is_some_and(|m| rect.contains(m)) {
            painter.circle_stroke(c, 35.0 * k, Stroke::new(3.0 * k, Color32::WHITE));
            let state = if *got { "received" } else { "not received yet" };
            pointed = Some(format!("{name}: {state}"));
        }
        x += 80.0;
        if x > 1800.0 {
            break;
        }
    }

    // The star the pointer is on: what it is, and what it needs.
    let line = pointed.unwrap_or_else(|| "Point at a star to see what it needs".to_string());
    let line = theme.fit(Face::Body, &line, (26.0 * k).round(), 1756.0 * k);
    theme.text_ink(&painter, Face::Body, at(82.0, 740.0), Align2::LEFT_CENTER, &line, (26.0 * k).round(), sub.clone());

    back_button(&painter, theme, k, &at, pointer, clicked, &mut close);
    paint_hand(ctx, cx, pad_pointer);
    if close && leaving.is_none() {
        cx.sfx(crate::ui::Sfx::Back);
    }
    fade(&cover, screen, since, leaving);
    close
}

pub(crate) fn fade(cover: &egui::Painter, screen: Rect, since: f32, leaving: Option<f32>) {
    let dark = match leaving {
        Some(t) => smooth(t / FADE_LEAVE),
        None => 1.0 - smooth((since - FADE_OUT) / FADE_IN),
    };
    cover.rect_filled(screen, 0.0, Color32::from_black_alpha((255.0 * dark) as u8));
}

/// The "Back" pill at the bottom left.
pub(crate) fn back_button(painter: &egui::Painter, theme: &crate::ui::theme::Theme, k: f32, at: &dyn Fn(f32, f32) -> Pos2, pointer: Option<Pos2>, clicked: bool, close: &mut bool) {
    let rect = Rect::from_min_max(at(40.0, 985.0), at(272.0, 1057.0));
    let hot = pointer.is_some_and(|m| rect.contains(m));
    if hot && clicked {
        *close = true;
    }
    let fill = if hot { Color32::from_rgb(250, 252, 255) } else { Color32::from_rgb(226, 238, 252) };
    painter.rect(rect, rect.height() * 0.5, fill, Stroke::new(5.0 * k, Color32::from_rgb(40, 130, 230)));
    painter.circle_filled(at(86.0, 1021.0), 26.0 * k, Color32::from_rgb(40, 130, 230));
    theme.text_ink(painter, Face::Body, at(86.0, 1021.0), Align2::CENTER_CENTER, "<", (30.0 * k).round(), Ink::plain(Color32::WHITE));
    theme.text_ink(painter, Face::Body, at(134.0, 1021.0), Align2::LEFT_CENTER, "Back", (30.0 * k).round(), Ink::plain(Color32::from_rgb(40, 56, 110)));
}

/// The pad's pointer is the game's pointing hand.
pub(crate) fn paint_hand(ctx: &egui::Context, cx: &Cx, pad_pointer: Option<Pos2>) {
    if let Some(at) = pad_pointer {
        let held = ctx.input(|i| i.pointer.primary_down());
        cx.theme.paint_pointer_at(ctx, at, held, cx.s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_of_the_forms_decode() {
        let ctx = egui::Context::default();
        for name in ["Bee Mushroom", "Boo Mushroom", "Spring Mushroom", "Fire Flower", "Rock Mushroom", "Cloud Flower", "Rainbow Star", "Dash Pepper", "Blimp Fruit", "Bulb Berry", "Spin Drill"] {
            assert!(item_picture(&ctx, name).is_some(), "{name}");
        }
    }
}
