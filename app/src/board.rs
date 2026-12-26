//! The AL66's shape, and the byte image the firmware keeps (store_t in store.h).

pub const COLS: usize = 17;
pub const ROWS: usize = 6;
pub const SIZE: usize = 1238;
pub const MACROS: usize = 8;
pub const STEPS: usize = 16;

const KNOB: usize = 612;
const COLORS: usize = 624;
const MACRO: usize = 930;
pub const SOLID: usize = 1186;
pub const STATUS_LIGHT: usize = 1189;
pub const DARK_BATTERY: usize = 1190;
pub const DARK_CABLE: usize = 1191;
const DOUBLE: usize = 1192;
const HOLD: usize = 1198;
pub const KNOB_CLICKS: usize = 1204;
pub const KNOB_BOOST: usize = 1205;
pub const DOUBLE_TIME: usize = 1206; // in 10 ms, like the next
pub const HOLD_TIME: usize = 1207;
pub const SIDE: usize = 1208;
pub const SIDE_MODE: usize = 1232;
pub const SIDE_COLOR: usize = 1233;
pub const SLEEP: usize = 1236;

/// Width of the drawing, in key units.
pub const WIDTH: f32 = 16.0;
pub const HEIGHT: f32 = 5.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Key(usize, usize), // column, row
    KnobRight,
    KnobLeft,
    KnobDouble,
    KnobHold,
}

pub const KNOB_PRESS: Slot = Slot::Key(15, 1);

pub struct Cap {
    pub slot: Slot,
    pub x: f32,
    pub y: f32,
    pub w: f32,
}

/// All 66 keys. The knob sits in the top right corner, at 15, 0.
pub fn caps() -> Vec<Cap> {
    let mut out = Vec::new();
    let mut row = |r: usize, keys: &[(usize, f32)], start: f32| {
        let mut x = start;
        for &(c, w) in keys {
            out.push(Cap { slot: Slot::Key(c, r), x, y: (r - 1) as f32, w });
            x += w;
        }
    };
    let run = |a: usize, b: usize| (a..=b).map(|c| (c, 1.0)).collect::<Vec<_>>();
    let with = |first: f32, mid: Vec<(usize, f32)>, end: &[(usize, f32)]| {
        let mut v = vec![(0, first)];
        v.extend(mid);
        v.extend_from_slice(end);
        v
    };
    row(1, &with(1.0, run(1, 12), &[(13, 2.0)]), 0.0);
    row(2, &with(1.5, run(1, 12), &[(13, 1.5), (15, 1.0)]), 0.0);
    row(3, &with(1.75, run(1, 11), &[(13, 2.25), (15, 1.0)]), 0.0);
    row(4, &with(2.25, run(1, 10), &[(13, 1.75), (14, 1.0), (15, 1.0)]), 0.0);
    row(5, &[(0, 1.25), (1, 1.25), (2, 1.25), (5, 6.25), (8, 1.25), (9, 1.25)], 0.0);
    row(5, &[(13, 1.0), (14, 1.0), (15, 1.0)], 13.0);
    out
}

pub fn code_at(layer: usize, slot: Slot) -> usize {
    match slot {
        Slot::Key(c, r) => (layer * ROWS * COLS + r * COLS + c) * 2,
        Slot::KnobRight => KNOB + layer * 4,
        Slot::KnobLeft => KNOB + layer * 4 + 2,
        Slot::KnobDouble => DOUBLE + layer * 2,
        Slot::KnobHold => HOLD + layer * 2,
    }
}

pub fn color_at(c: usize, r: usize) -> usize {
    COLORS + (r * COLS + c) * 3
}

pub fn step_at(n: usize, step: usize) -> usize {
    MACRO + (n * STEPS + step) * 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_66_keys_without_overlaps() {
        let k = caps();
        assert_eq!(k.len(), 66);
        for (i, a) in k.iter().enumerate() {
            assert!(a.x + a.w <= WIDTH && a.y < HEIGHT);
            for b in &k[i + 1..] {
                assert!(a.slot != b.slot);
                assert!(a.y != b.y || a.x + a.w <= b.x || b.x + b.w <= a.x);
            }
        }
        assert!(!k.iter().any(|a| a.y == 0.0 && a.x + a.w > 15.0), "the knob's corner is free");
    }

    #[test]
    fn offsets_match_the_firmware() {
        assert_eq!(code_at(2, Slot::Key(16, 5)) + 2, KNOB);
        assert_eq!(code_at(2, Slot::KnobLeft) + 2, COLORS);
        assert_eq!(color_at(16, 5) + 3, MACRO);
        assert_eq!(step_at(7, 15) + 2, SOLID);
        assert_eq!(DARK_CABLE + 1, code_at(0, Slot::KnobDouble));
        assert_eq!(code_at(2, Slot::KnobHold) + 2, KNOB_CLICKS);
        assert_eq!((SIDE_COLOR + 3, SLEEP + 2), (SLEEP, SIZE));
    }
}
