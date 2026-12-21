//! The Luma Shop's board: the game holds still under a dimmed picture and a blue panel lists the shelves, each with what it holds (and for
//! whom), its price in Star Bits and whether it is sold. A shelf is chosen with Up and Down (or the pointer) and bought with Enter (or a
//! click, or A); a small window asks to confirm. Escape or Back closes it (or the window).

use crate::shop;
use crate::ui::theme::{Face, Ink};
use crate::ui::{Cx, NavInput, Sfx, color};
use egui::{Align2, Color32, Id, Order, Pos2, Rect, Stroke, pos2, vec2};

const PANEL_RING: Color32 = Color32::from_rgb(108, 140, 224);
const SUB: Color32 = Color32::from_rgb(210, 220, 255);

/// A number with thousands separated by commas.
fn group(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The colour of a shelf's tag: what the item is worth to its owner.
fn class_of(flags: i64) -> (&'static str, Color32) {
    if flags & 1 != 0 {
        ("Progression", Color32::from_rgb(190, 150, 255))
    } else if flags & 4 != 0 {
        ("Trap", Color32::from_rgb(255, 130, 110))
    } else if flags & 2 != 0 {
        ("Useful", Color32::from_rgb(120, 170, 255))
    } else {
        ("Filler", Color32::from_rgb(120, 220, 220))
    }
}

/// Seconds the game takes to fade to black before the board, and the board to come out of the black.
pub const FADE_OUT: f32 = 0.45;
pub const FADE_IN: f32 = 0.5;

pub(crate) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The board's backdrop: a purple-to-blue night with a faint grid and stars.
pub(crate) fn backdrop(painter: &egui::Painter, screen: Rect, time: f64, k: f32) {
    let mut mesh = egui::Mesh::default();
    let corners = [
        (screen.left_top(), Color32::from_rgb(74, 46, 138)),
        (screen.right_top(), Color32::from_rgb(34, 118, 160)),
        (screen.right_bottom(), Color32::from_rgb(30, 38, 126)),
        (screen.left_bottom(), Color32::from_rgb(44, 26, 106)),
    ];
    for (pos, color) in corners {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
    let grid = Stroke::new(1.0_f32, Color32::from_white_alpha(10));
    let step = 100.0 * k;
    let mut x = screen.left();
    while x < screen.right() {
        painter.line_segment([pos2(x, screen.top()), pos2(x, screen.bottom())], grid);
        x += step;
    }
    let mut y = screen.top();
    while y < screen.bottom() {
        painter.line_segment([pos2(screen.left(), y), pos2(screen.right(), y)], grid);
        y += step;
    }
    let mut seed = 0x2545_f491u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    for _ in 0..110 {
        let (x, y, phase, size) = (next(), next(), next() * 6.28, 1.0 + next() * 1.6);
        let alpha = (70.0 + 60.0 * ((time as f32 * 1.3 + phase).sin() * 0.5 + 0.5)) as u8;
        painter.circle_filled(pos2(screen.left() + x * screen.width(), screen.top() + y * screen.height()), size * k, Color32::from_white_alpha(alpha));
    }
}

/// A picture of the game kept in the binary, as a texture of this egui context (made once).
pub(crate) fn picture(ctx: &egui::Context, key: &'static str, bytes: &'static [u8]) -> Option<egui::TextureHandle> {
    let id = Id::new(("ap_shop_picture", key));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &buffer[..info.buffer_size()]);
    let texture = ctx.load_texture(format!("shop {key}"), image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

pub(crate) fn draw_picture(painter: &egui::Painter, texture: &egui::TextureHandle, rect: Rect) {
    painter.image(texture.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

/// The round badge of a shelf: the Archipelago logo on a gold disc.
fn badge(painter: &egui::Painter, logo: Option<&egui::TextureHandle>, at: Pos2, r: f32) {
    painter.circle_filled(at, r, Color32::from_rgb(246, 200, 72));
    painter.circle_filled(at, r * 0.88, Color32::from_rgb(252, 236, 176));
    if let Some(logo) = logo {
        // A dark edge round the petals, so they stand out of the pale disc.
        let rect = Rect::from_center_size(at, vec2(r * 1.45, r * 1.45));
        let edge = (r * 0.04).max(1.5);
        for step in 0..12 {
            let a = step as f32 * std::f32::consts::TAU / 12.0;
            painter.image(logo.id(), rect.translate(vec2(a.cos(), a.sin()) * edge), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_rgb(20, 16, 40));
        }
        draw_picture(painter, logo, rect);
    }
}

/// Seconds the board takes to go dark when it is left (and the game to come back out of the dark: [`FADE_IN`]).
pub const FADE_LEAVE: f32 = 0.35;

/// The game coming back after the board: black, then clear. `since`: seconds since the board closed.
pub fn return_cover(ctx: &egui::Context, since: f32) {
    let alpha = 1.0 - smooth(since / FADE_IN);
    if alpha > 0.0 {
        let cover = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("ap_shop_return")));
        cover.rect_filled(ctx.screen_rect(), 0.0, Color32::from_black_alpha((alpha * 255.0) as u8));
    }
}

/// Draws the board; returns whether it is to close. `since` is how long ago it opened: the game goes dark first, then the board comes out of the dark.
pub fn draw(ctx: &egui::Context, cx: &Cx, keys: NavInput, pad_pointer: Option<Pos2>, since: f32, leaving: Option<f32>) -> bool {
    // The board is for the stick and the cross (and the keyboard): the pad's pointer does nothing here.
    let pad_active = pad_pointer.is_some();
    let pad_pointer: Option<Pos2> = None;
    sb4_text_snap(ctx, true);
    let close = draw_board(ctx, cx, keys, pad_pointer, pad_active, since, leaving);
    sb4_text_snap(ctx, false);
    close
}

pub(crate) fn sb4_text_snap(ctx: &egui::Context, on: bool) {
    crate::ui::theme::Theme::snap_text(on.then(|| ctx.pixels_per_point()));
}

fn draw_board(ctx: &egui::Context, cx: &Cx, keys: NavInput, pad_pointer: Option<Pos2>, pad_active: bool, since: f32, leaving: Option<f32>) -> bool {
    // Leaving: the board waits for the dark, and takes no more keys.
    let keys = if leaving.is_some() { NavInput::default() } else { keys };
    let pad_active = pad_active || leaving.is_some();
    let mut close = false;
    let screen = ctx.screen_rect();
    let s = cx.s;
    let theme = cx.theme;
    let cover = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("ap_shop_cover")));
    if since < FADE_OUT {
        cover.rect_filled(screen, 0.0, Color32::from_black_alpha((smooth(since / FADE_OUT) * 255.0) as u8));
        return false;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::new("ap_shop_board")));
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
    // The title's edge is two whole pixels, so it stays sharp.
    let title_ink = Ink::gradient(Color32::from_rgb(255, 246, 180), Color32::from_rgb(255, 184, 48)).outlined(Color32::from_rgb(120, 62, 8), 2.0 / ctx.pixels_per_point()).shadowed(Color32::from_black_alpha(110));
    let sub = Ink::plain(SUB);
    let text_px = 30.0 * k;
    let logo = picture(ctx, "archipelago", include_bytes!("../assets/shop/archipelago.png"));
    let star = picture(ctx, "star_bit", include_bytes!("../assets/shop/star_bit.png"));
    if let Some(star) = &star {
        draw_picture(&painter, star, Rect::from_center_size(at(118.0, 126.0), vec2(84.0, 84.0) * k));
    }
    theme.text_ink(&painter, Face::Title, at(170.0, 128.0), Align2::LEFT_CENTER, "Star Bits Shop", (48.0 * k).round(), title_ink);

    let Some(data) = shop::get() else {
        theme.text_ink(&painter, Face::Body, panel.center(), Align2::CENTER_CENTER, "The shop is not open yet (not connected to the multiworld)", text_px, sub);
        let leave = keys.back || ctx.input(|i| i.pointer.primary_pressed());
        cover.rect_filled(screen, 0.0, Color32::from_black_alpha((255.0 * (1.0 - smooth((since - FADE_OUT) / FADE_IN))) as u8));
        return leave;
    };

    let (mouse, clicked) = if pad_active { (None, false) } else { ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed())) };
    let count = data.shelves.len();
    let dialog = shop::asking();
    let mut selected = shop::selected().min(count.saturating_sub(1));
    let selected_before = selected;
    theme.text_ink(&painter, Face::Body, at(1838.0, 236.0), Align2::RIGHT_CENTER, &format!("Star Bits: {}", group(data.wallet)), (28.0 * k).round(), white.clone());
    theme.text_ink(&painter, Face::Body, at(1838.0, 126.0), Align2::RIGHT_CENTER, &format!("{} / {}", if count == 0 { 0 } else { selected + 1 }, count), (34.0 * k).round(), white.clone());
    let note_id = Id::new("ap_shop_note");
    let note: Option<(String, f64)> = ctx.data(|d| d.get_temp(note_id));
    let note = note.filter(|(_, at)| cx.time - at < 2.5 && cx.time >= *at).map(|(text, _)| text);
    if let Some(note) = &note {
        theme.text_ink(&painter, Face::Body, at(90.0, 236.0), Align2::LEFT_CENTER, note, (26.0 * k).round(), Ink::plain(Color32::from_rgb(255, 150, 140)));
    } else if !data.message.is_empty() {
        theme.text_ink(&painter, Face::Body, at(90.0, 236.0), Align2::LEFT_CENTER, &data.message, (26.0 * k).round(), gold.clone());
    }

    // The shelves: two columns, three rows in view, the rest scrolled to.
    const COLS: usize = 2;
    const VIEW_ROWS: usize = 3;
    let rows = count.div_ceil(COLS);
    let mut chosen: Option<usize> = None;
    if dialog.is_none() {
        if count > 0 {
            if keys.up && selected >= COLS {
                selected -= COLS;
            }
            if keys.down && selected + COLS < count {
                selected += COLS;
            } else if keys.down && selected / COLS + 1 < rows {
                selected = count - 1;
            }
            if keys.left && selected % COLS > 0 {
                selected -= 1;
            }
            if keys.right && selected % COLS + 1 < COLS && selected + 1 < count {
                selected += 1;
            }
        }
        if keys.select && pad_pointer.is_none() {
            chosen = Some(selected);
        }
        close = keys.back;
    }
    let top_id = Id::new("ap_shop_top_row");
    let shown_id = Id::new("ap_shop_shown_row");
    let mut top_row: usize = ctx.data(|d| d.get_temp(top_id)).unwrap_or(0);
    let sel_row = selected / COLS;
    if sel_row < top_row {
        top_row = sel_row;
    }
    if sel_row >= top_row + VIEW_ROWS {
        top_row = sel_row + 1 - VIEW_ROWS;
    }
    top_row = top_row.min(rows.saturating_sub(VIEW_ROWS));
    let mut shown: f32 = ctx.data(|d| d.get_temp(shown_id)).unwrap_or(top_row as f32);
    shown += (top_row as f32 - shown) * 0.28;
    if (top_row as f32 - shown).abs() < 0.004 {
        shown = top_row as f32;
    }
    ctx.data_mut(|d| {
        d.insert_temp(top_id, top_row);
        d.insert_temp(shown_id, shown);
    });
    if shown != top_row as f32 {
        ctx.request_repaint();
    }
    let view = area_of(48.0, 290.0, 1872.0, 946.0);
    let clipped = painter.with_clip_rect(view);
    let (col_x, card_w, card_h, pitch) = ([82.0f32, 962.0], 848.0f32, 180.0f32, 214.0f32);
    // The selected card is drawn last, over its neighbours.
    let mut order: Vec<usize> = (0..count).filter(|&i| i != selected).collect();
    if count > 0 {
        order.push(selected);
    }
    for i in order {
        let (row, col) = (i / COLS, i % COLS);
        let y = 322.0 + (row as f32 - shown) * pitch;
        if y + card_h < 280.0 || y > 960.0 {
            continue;
        }
        let shelf = &data.shelves[i];
        let base = area_of(col_x[col], y, col_x[col] + card_w, y + card_h);
        let hot = dialog.is_none() && view.contains(mouse.unwrap_or(pos2(-1.0, -1.0))) && mouse.is_some_and(|m| base.contains(m));
        if hot && ctx.input(|i| i.pointer.delta() != vec2(0.0, 0.0)) {
            selected = i;
        }
        if hot && clicked {
            selected = i;
            chosen = Some(i);
        }
        let on = i == selected;
        let rect = if on { base.expand2(vec2(10.0, 8.0) * k) } else { base };
        if on {
            clipped.rect_filled(rect.expand(7.0 * k), 26.0 * k, Color32::from_rgb(206, 210, 230));
        } else {
            clipped.rect_filled(rect.translate(vec2(3.0, 5.0) * k), 20.0 * k, Color32::from_black_alpha(80));
        }
        let fill = if shelf.sold { Color32::from_rgb(62, 62, 222) } else { Color32::from_rgb(40, 40, 150) };
        clipped.rect(rect, 20.0 * k, fill, Stroke::new(5.0 * k, Color32::from_rgb(255, 204, 70)));
        let cy = rect.center().y;
        badge(&clipped, logo.as_ref(), pos2(rect.left() + 98.0 * k, cy), 64.0 * k);
        let (name, tag, tint) = if shelf.unknown {
            ("???".to_string(), "", Color32::from_gray(150))
        } else {
            let (tag, tint) = class_of(shelf.flags);
            (shelf.item.clone(), tag, tint)
        };
        let who = if shelf.unknown || shelf.owner.is_empty() { String::new() } else { format!(" for {}", shelf.owner) };
        let title = theme.fit(Face::Body, &format!("{}. {}{}", i + 1, name, who), 34.0 * k, rect.width() - 220.0 * k);
        theme.text_ink(&clipped, Face::Body, pos2(rect.left() + 198.0 * k, cy - 22.0 * k).round(), Align2::LEFT_CENTER, &title, (34.0 * k).round(), white.clone());
        let afford = data.wallet >= shelf.price;
        let (status, ink) = if shelf.sold {
            ("Bought!".to_string(), white.clone())
        } else if afford {
            (format!("{} Star Bits", group(shelf.price)), gold.clone())
        } else {
            (format!("{} Star Bits", group(shelf.price)), Ink::plain(Color32::from_rgb(255, 150, 140)))
        };
        theme.text_ink(&clipped, Face::Body, pos2(rect.left() + 198.0 * k, cy + 27.0 * k).round(), Align2::LEFT_CENTER, &status, (25.0 * k).round(), ink);
        if !tag.is_empty() && !shelf.sold {
            theme.text_ink(&clipped, Face::Body, pos2(rect.right() - 26.0 * k, cy + 27.0 * k).round(), Align2::RIGHT_CENTER, tag, (22.0 * k).round(), Ink::plain(tint));
        }
    }
    shop::set_selected(selected);
    if selected != selected_before && dialog.is_none() {
        cx.sfx(Sfx::Hover);
    }
    // The scroll bar.
    if rows > VIEW_ROWS {
        let track = area_of(1842.0, 310.0, 1854.0, 935.0);
        painter.rect_filled(track, 6.0 * k, Color32::from_rgb(10, 14, 52));
        let span = (rows - VIEW_ROWS) as f32;
        let len = track.height() * VIEW_ROWS as f32 / rows as f32;
        let y = track.top() + (track.height() - len) * (shown / span).clamp(0.0, 1.0);
        painter.rect_filled(Rect::from_min_size(pos2(track.left(), y), vec2(track.width(), len)), 6.0 * k, Color32::from_rgb(196, 198, 214));
    }

    // The keys, as the game's own screens show them.
    let pill = area_of(40.0, 985.0, 272.0, 1057.0);
    painter.rect(pill, 36.0 * k, Color32::from_rgb(44, 58, 206), Stroke::new(4.0 * k, Color32::from_rgb(110, 160, 255)));
    painter.circle_filled(at(80.0, 1021.0), 26.0 * k, Color32::from_rgb(70, 130, 255));
    let arrow = Stroke::new(5.0 * k, Color32::WHITE);
    painter.line_segment([at(92.0, 1021.0), at(70.0, 1021.0)], arrow);
    painter.line_segment([at(78.0, 1010.0), at(67.0, 1021.0)], arrow);
    painter.line_segment([at(78.0, 1032.0), at(67.0, 1021.0)], arrow);
    theme.text_ink(&painter, Face::Body, at(130.0, 1021.0), Align2::LEFT_CENTER, "Back", (28.0 * k).round(), white.clone());
    theme.text_ink(&painter, Face::Body, at(1660.0, 1022.0), Align2::RIGHT_CENTER, "Buy", (27.0 * k).round(), sub.clone());
    let plus = at(1743.0, 1022.0);
    painter.rect_filled(Rect::from_center_size(plus, vec2(34.0, 11.0) * k), 3.0 * k, Color32::WHITE);
    painter.rect_filled(Rect::from_center_size(plus, vec2(11.0, 34.0) * k), 3.0 * k, Color32::WHITE);
    theme.text_ink(&painter, Face::Body, at(1868.0, 1022.0), Align2::RIGHT_CENTER, "Select", (27.0 * k).round(), sub.clone());
    let text_px = 20.0 * s;

    // The question.
    if let Some(index) = dialog {
        let shelf = data.shelves.get(index);
        let box_rect = Rect::from_center_size(screen.center(), vec2((screen.width() * 0.5).max(320.0 * s), 170.0 * s));
        painter.rect_filled(screen, 0.0, Color32::from_black_alpha(110));
        let mut f = cx.panel_style();
        f.rim = Color32::WHITE;
        theme.game_box(&painter, box_rect, f);
        let line = match shelf {
            Some(sh) if sh.unknown => format!("Buy shelf {} for {} Star Bits?", index + 1, sh.price),
            Some(sh) => format!("Buy {} for {} Star Bits?", sh.item, sh.price),
            None => String::new(),
        };
        let line = theme.fit(Face::Body, &line, text_px, box_rect.width() - 30.0 * s);
        theme.text_ink(&painter, Face::Body, box_rect.center_top() + vec2(0.0, 36.0 * s), Align2::CENTER_CENTER, &line, text_px, Ink::plain(color::PLATE_TEXT));
        let bw = 120.0 * s;
        let bh = 40.0 * s;
        let yes = Rect::from_center_size(pos2(box_rect.center().x - 80.0 * s, box_rect.bottom() - 50.0 * s), vec2(bw, bh));
        let no = Rect::from_center_size(pos2(box_rect.center().x + 80.0 * s, box_rect.bottom() - 50.0 * s), vec2(bw, bh));
        let mut yes_pick = shop::asking_yes();
        if keys.left || keys.right || keys.up || keys.down {
            yes_pick = !yes_pick;
        }
        let (yes_hot, no_hot) = (mouse.is_some_and(|m| yes.contains(m)), mouse.is_some_and(|m| no.contains(m)));
        if yes_hot {
            yes_pick = true;
        }
        if no_hot {
            yes_pick = false;
        }
        if yes_pick != shop::asking_yes() {
            cx.sfx(Sfx::Hover);
        }
        shop::set_asking_yes(yes_pick);
        for (rect, label, on) in [(yes, "Buy", yes_pick), (no, "Cancel", !yes_pick)] {
            theme.game_box(&painter, rect, cx.button_style(bh, on, on));
            theme.text_ink(&painter, Face::Body, rect.center(), Align2::CENTER_CENTER, label, text_px, Ink::plain(color::PLATE_TEXT));
        }
        let accept = (clicked && yes_hot) || (keys.select && pad_pointer.is_none() && yes_pick) || (keys.select && pad_pointer.is_some() && yes_pick && !yes_hot && !no_hot);
        let refuse = keys.back || (clicked && no_hot) || (keys.select && pad_pointer.is_none() && !yes_pick);
        if accept {
            cx.sfx(Sfx::Play);
            shop::request_buy(index);
            shop::set_asking(None);
        } else if refuse {
            cx.sfx(Sfx::Back);
            shop::set_asking(None);
        }
        close = false;
    } else if let Some(i) = chosen {
        match data.shelves.get(i) {
            Some(sh) if sh.sold => cx.sfx(Sfx::Back),
            Some(sh) if data.wallet < sh.price => {
                // Not enough Star Bits: no question, a buzz and a line.
                cx.sfx(Sfx::Back);
                ctx.data_mut(|d| d.insert_temp(note_id, ("Not enough Star Bits".to_string(), cx.time)));
            }
            Some(_) => {
                cx.sfx(Sfx::Select);
                shop::set_asking(Some(i));
                shop::set_asking_yes(true);
            }
            None => {}
        }
    }
    let dark = match leaving {
        Some(t) => smooth(t / FADE_LEAVE),
        None => 1.0 - smooth((since - FADE_OUT) / FADE_IN),
    };
    cover.rect_filled(screen, 0.0, Color32::from_black_alpha((255.0 * dark) as u8));
    if close {
        cx.sfx(Sfx::Back);
    }
    close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_of_the_board_decode() {
        let ctx = egui::Context::default();
        assert!(picture(&ctx, "star_bit", include_bytes!("../assets/shop/star_bit.png")).is_some());
        assert!(picture(&ctx, "archipelago", include_bytes!("../assets/shop/archipelago.png")).is_some());
        assert_eq!(group(2401), "2,401");
        assert_eq!(group(0), "0");
    }
}
