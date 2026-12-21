//! The Archipelago page of the launcher's settings: the room the game joins (server, slot, password). They are kept in the
//! settings file's `[archipelago]` table, which the game reads when it starts; an `archipelago.toml` beside it keeps the other
//! options and the tests. Typing needs the launcher's window, so the game's own menu does not have this page.

use crate::settings::Pages;
use crate::ui::widgets::{self, Rows};
use crate::ui::{Cx, color};
use egui::{Id, Ui};

impl Pages<'_> {
    pub fn archipelago(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows) {
        let room = &mut self.settings.archipelago;
        rows.heading(ui, cx, "Room");
        let fields: [(&str, &str, &str, bool, &mut String); 3] = [
            ("Server", "ap_server", "archipelago.gg:38281", false, &mut room.server),
            ("Slot name", "ap_slot", "the name in your YAML", false, &mut room.slot),
            ("Password", "ap_password", "empty if the room has none", true, &mut room.password),
        ];
        for (label, id, hint, secret, value) in fields {
            let control = rows.labeled(ui, cx, label, true);
            let enter = rows.keys().is_some_and(|k| k.select);
            widgets::text_field(ui, cx, control, Id::new(id), value, hint, secret, enter, false);
        }
        rows.space(6.0);
        if room.is_set() {
            rows.note(ui, cx, "The game joins this room when it starts, and plays it as a multiworld game.", color::FAINT);
        } else {
            rows.note(ui, cx, "With the server and the slot name left empty, the game is the plain game.", color::FAINT);
        }
        rows.note(ui, cx, "Click a field to type in it; Enter is done. The password is kept in the settings file as it is typed.", color::FAINT);

        rows.space(10.0);
        rows.heading(ui, cx, "Advanced (for development)");
        rows.note(ui, cx, "Only for the people who work on the mod: a wrong line can break the connection or the game. Leave it empty to play.", color::FAINT);
        let rect = rows.row(ui, cx, 150.0);
        let enter = rows.keys().is_some_and(|k| k.select);
        let hint = "debug_ship = false\nskip_intro = false";
        widgets::text_field(ui, cx, rect, Id::new("ap_options"), &mut room.options, hint, false, enter, true);
        rows.note(ui, cx, "One option a line, as in archipelago.toml, after the file's own lines. On or off: debug_ship (the test ground on the ship), skip_intro, open_luigi_door, zoom_out, real_freeze, shop_luma, fast_demos, count_stars, apply_stars. Also shop_luma_color = 3 and world_keys = 1,3.", color::FAINT);
    }
}
