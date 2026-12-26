//! `unlock_transformations`: the power-ups, Yoshi and Yoshi's fruits that the multiworld locks until their item is received.
//!
//! A locked thing is left alone: the pickup stays where it is, with no sound, no popup, nothing. Each hook answers "not taken"
//! for a locked form and runs the game's own code for the others. Which forms are locked (a bit of `archipelago::FORM_ITEMS`)
//! comes from the slot data of the multiworld, or from `locked_forms` of `archipelago.toml` for a test.

use crate::archipelago::form_locked;
use sb4_runtime::Cpu;

unsafe extern "Rust" {
    /// `MorphItemObjNeo::doGet(this, sensor, other)`: the power-up pickup. Returns 1 when it was taken.
    safe fn orig_fn_802d2f80(c: &mut Cpu);
}

/// The bits of `FORM_ITEMS`.
const BEE: u32 = 0;
const BOO: u32 = 1;
const SPRING: u32 = 2;
const FIRE: u32 = 3;
const ROCK: u32 = 4;
const CLOUD: u32 = 5;
const RAINBOW: u32 = 6;
const YOSHI: u32 = 7;
const DASH: u32 = 8;
const BLIMP: u32 = 9;
const BULB: u32 = 10;
const DRILL: u32 = 11;

/// What `MorphItemObjNeo`'s virtual function at +0x74 (`getPowerUp`, one `li`) is for each form it makes, by its address.
/// The Ice Flower and the Foo have none here: the first has no model in this game, the second is not in the list.
const POWER_UP_GETTERS: [(u32, u32); 5] = [(0x8034_3120, BEE), (0x8034_3110, BOO), (0x802d_4790, SPRING), (0x802d_4780, FIRE), (0x802d_4770, ROCK)];

/// The start and the size of the virtual table of `BenefitItemInvincible` (the Rainbow Star).
const RAINBOW_VTABLE: (u32, u32) = (0x8069_BEBC, 0x9c);

/// The power-up pickup of the Bee, Boo, Spring and Fire forms and of the Rock Mushroom.
#[unsafe(no_mangle)]
pub fn hle_form_doget(c: &mut Cpu) {
    let this = c.r[3];
    let vtable = c.mem.r32(this);
    let getter = c.mem.r32(vtable.wrapping_add(0x74));
    if let Some((_, bit)) = POWER_UP_GETTERS.iter().find(|(f, _)| *f == getter) {
        if form_locked(*bit) {
            c.r[3] = 0;
            return;
        }
    }
    c.r[3] = this;
    orig_fn_802d2f80(c);
}

/// The Cloud Flower: its pickup answers whether the cloud form was given (`SpinCloudItem::updatePlayerPowerUp`).
#[unsafe(no_mangle)]
pub fn hle_form_cloud(c: &mut Cpu) {
    if form_locked(CLOUD) {
        c.r[3] = 0;
        return;
    }
    orig_fn_8030b500(c);
}

/// The items of the Rainbow Star's family: `BenefitItemObj::canGetItem`. Only the Rainbow Star is checked.
#[unsafe(no_mangle)]
pub fn hle_form_benefit(c: &mut Cpu) {
    let vptr = c.mem.r32(c.r[3]);
    if vptr >= RAINBOW_VTABLE.0 && vptr < RAINBOW_VTABLE.0 + RAINBOW_VTABLE.1 && form_locked(RAINBOW) {
        c.r[3] = 0;
        return;
    }
    orig_fn_80277a20(c);
}

/// Riding Yoshi (the routine `Yoshi::receiveMsgPlayerAttack` calls when Mario hits the saddled Yoshi): nothing happens.
#[unsafe(no_mangle)]
pub fn hle_form_yoshi(c: &mut Cpu) {
    if form_locked(YOSHI) {
        return;
    }
    orig_fn_8040cc40(c);
}

/// The Bulb Berry (`LightFruit::isEatable`).
#[unsafe(no_mangle)]
pub fn hle_form_bulb(c: &mut Cpu) {
    if form_locked(BULB) {
        c.r[3] = 0;
        return;
    }
    orig_fn_802c4800(c);
}

/// The Blimp Fruit (`BalloonFruit`'s predicate of being eatable).
#[unsafe(no_mangle)]
pub fn hle_form_blimp(c: &mut Cpu) {
    if form_locked(BLIMP) {
        c.r[3] = 0;
        return;
    }
    orig_fn_80272d60(c);
}

/// The Dash Pepper's effect (`MR::startDashYoshiMode`): the pepper is eaten but Yoshi does not run. It has no "can he eat it"
/// question in the game, so this is the only place to stop it.
#[unsafe(no_mangle)]
pub fn hle_form_dash(c: &mut Cpu) {
    if form_locked(DASH) {
        return;
    }
    orig_fn_804225f0(c);
}

/// The start and the size of the virtual table of `DashFruit` (the Dash Pepper).
const DASH_VTABLE: (u32, u32) = (0x8069_F180, 0xd8);

/// `StemFruit`'s "can it be taken now" (the nerve is Wait, Trampled, Spin or Shake), which the grabs and the pulls of the stem ask for:
/// a Dash Pepper whose item was not received answers no, so Yoshi cannot take it at all. The other stem fruits are left alone.
#[unsafe(no_mangle)]
pub fn hle_form_dash_pick(c: &mut Cpu) {
    let vptr = c.mem.r32(c.r[3]);
    if vptr >= DASH_VTABLE.0 && vptr < DASH_VTABLE.0 + DASH_VTABLE.1 && form_locked(DASH) {
        c.r[3] = 0;
        return;
    }
    orig_fn_8031c780(c);
}

/// The Spin Drill (`ItemDrill::receiveMsgItemGet`): it stays where it is.
#[unsafe(no_mangle)]
pub fn hle_form_drill(c: &mut Cpu) {
    if form_locked(DRILL) {
        c.r[3] = 0;
        return;
    }
    orig_fn_802b6200(c);
}

unsafe extern "Rust" {
    safe fn orig_fn_802b6200(c: &mut Cpu);
    safe fn orig_fn_8030b500(c: &mut Cpu);
    safe fn orig_fn_80277a20(c: &mut Cpu);
    safe fn orig_fn_8040cc40(c: &mut Cpu);
    safe fn orig_fn_802c4800(c: &mut Cpu);
    safe fn orig_fn_80272d60(c: &mut Cpu);
    safe fn orig_fn_804225f0(c: &mut Cpu);
    safe fn orig_fn_8031c780(c: &mut Cpu);
}
