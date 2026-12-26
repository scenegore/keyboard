//! Key codes the firmware understands, with short labels.

pub const NONE: u16 = 0;
pub const PASS: u16 = 1;
pub const FN: u16 = 0x5222;
const CUSTOM: u16 = 0x7e40;
pub const MACRO: u16 = CUSTOM + 12;
pub const EFFECT: u16 = CUSTOM;
pub const LIGHTS: u16 = CUSTOM + 2;
pub const LIGHT_UP: u16 = CUSTOM + 3;
pub const LIGHT_DOWN: u16 = CUSTOM + 4;

pub struct Group {
    pub name: &'static str,
    pub keys: &'static [(u16, &'static str)],
}

pub const GROUPS: &[Group] = &[
    Group { name: "Letters", keys: &[
        (4, "A"), (5, "B"), (6, "C"), (7, "D"), (8, "E"), (9, "F"), (10, "G"), (11, "H"), (12, "I"), (13, "J"), (14, "K"), (15, "L"), (16, "M"),
        (17, "N"), (18, "O"), (19, "P"), (20, "Q"), (21, "R"), (22, "S"), (23, "T"), (24, "U"), (25, "V"), (26, "W"), (27, "X"), (28, "Y"), (29, "Z"),
    ] },
    Group { name: "Numbers", keys: &[
        (30, "1"), (31, "2"), (32, "3"), (33, "4"), (34, "5"), (35, "6"), (36, "7"), (37, "8"), (38, "9"), (39, "0"),
        (0x35, "`"), (0x2d, "-"), (0x2e, "="), (0x2f, "["), (0x30, "]"), (0x31, "\\"), (0x33, ";"), (0x34, "'"), (0x36, ","), (0x37, "."), (0x38, "/"),
    ] },
    Group { name: "Editing", keys: &[
        (0x29, "Esc"), (0x2b, "Tab"), (0x2c, "Space"), (0x28, "Enter"), (0x2a, "Backspace"), (0x4c, "Del"), (0x49, "Ins"),
        (0x4a, "Home"), (0x4d, "End"), (0x4b, "PgUp"), (0x4e, "PgDn"), (0x52, "Up"), (0x51, "Down"), (0x50, "Left"), (0x4f, "Right"),
        (0x39, "Caps"), (0x46, "PrtSc"), (0x47, "ScrLk"), (0x48, "Pause"), (0x65, "Menu"),
    ] },
    Group { name: "Modifiers", keys: &[
        (0xe0, "Ctrl"), (0xe1, "Shift"), (0xe2, "Alt"), (0xe3, "Super"), (0xe4, "R Ctrl"), (0xe5, "R Shift"), (0xe6, "R Alt"), (0xe7, "R Super"), (FN, "Fn"),
    ] },
    Group { name: "F keys", keys: &[
        (0x3a, "F1"), (0x3b, "F2"), (0x3c, "F3"), (0x3d, "F4"), (0x3e, "F5"), (0x3f, "F6"), (0x40, "F7"), (0x41, "F8"), (0x42, "F9"), (0x43, "F10"), (0x44, "F11"), (0x45, "F12"),
        (0x68, "F13"), (0x69, "F14"), (0x6a, "F15"), (0x6b, "F16"), (0x6c, "F17"), (0x6d, "F18"), (0x6e, "F19"), (0x6f, "F20"), (0x70, "F21"), (0x71, "F22"), (0x72, "F23"), (0x73, "F24"),
    ] },
    Group { name: "Media", keys: &[
        (0xa8, "Mute"), (0xa9, "Vol +"), (0xaa, "Vol -"), (0xae, "Play"), (0xab, "Next"), (0xac, "Prev"), (0xad, "Stop"),
        (0xbd, "Bright +"), (0xbe, "Bright -"), (0xb2, "Calc"), (0xb1, "Mail"), (0xb5, "Browser"),
    ] },
    Group { name: "Keyboard", keys: &[
        (CUSTOM + 2, "Lights"), (CUSTOM, "Effect"), (CUSTOM + 1, "Colour"), (CUSTOM + 3, "Light +"), (CUSTOM + 4, "Light -"), (CUSTOM + 5, "Faster"), (CUSTOM + 6, "Slower"),
        (CUSTOM + 11, "2.4G"), (CUSTOM + 8, "BT 1"), (CUSTOM + 9, "BT 2"), (CUSTOM + 10, "BT 3"), (CUSTOM + 7, "Test"),
    ] },
    Group { name: "Macros", keys: &[
        (MACRO, "Macro 1"), (MACRO + 1, "Macro 2"), (MACRO + 2, "Macro 3"), (MACRO + 3, "Macro 4"),
        (MACRO + 4, "Macro 5"), (MACRO + 5, "Macro 6"), (MACRO + 6, "Macro 7"), (MACRO + 7, "Macro 8"),
    ] },
];

pub fn label(code: u16) -> String {
    match code {
        NONE | PASS => String::new(),
        _ => GROUPS
            .iter()
            .flat_map(|g| g.keys)
            .find(|k| k.0 == code)
            .map_or_else(|| format!("{code:04X}"), |k| k.1.to_owned()),
    }
}

/// The chord that types a character on a US layout: modifiers and usage.
pub fn chord(c: char) -> Option<(u8, u8)> {
    const PLAIN: &str = "1234567890\n\u{1b}\u{8}\t -=[]\\\u{0};'`,./";
    const SHIFT: &str = "!@#$%^&*()\u{0}\u{0}\u{0}\u{0}\u{0}_+{}|\u{0}:\"~<>?";
    if c == '\0' {
        return None;
    }
    if c.is_ascii_alphabetic() {
        return Some((if c.is_ascii_uppercase() { 2 } else { 0 }, c.to_ascii_lowercase() as u8 - b'a' + 4));
    }
    let at = |s: &str| s.chars().position(|x| x == c).map(|i| 30 + i as u8);
    at(PLAIN).map(|u| (0, u)).or_else(|| at(SHIFT).map(|u| (2, u)))
}

pub fn step_label(mods: u8, key: u8) -> String {
    if key == 0xff {
        return format!("wait {} ms", mods as u32 * 20);
    }
    let mut s = String::new();
    for (bit, name) in [(0x11, "Ctrl"), (0x22, "Shift"), (0x44, "Alt"), (0x88, "Super")] {
        if mods & bit != 0 {
            s += name;
            s.push('+');
        }
    }
    if key == 0 { s.trim_end_matches('+').to_owned() } else { s + &label(key as u16) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing() {
        assert_eq!(chord('a'), Some((0, 4)));
        assert_eq!(chord('Z'), Some((2, 29)));
        assert_eq!(chord('0'), Some((0, 0x27)));
        assert_eq!(chord('\n'), Some((0, 0x28)));
        assert_eq!(chord(' '), Some((0, 0x2c)));
        assert_eq!(chord('_'), Some((2, 0x2d)));
        assert_eq!(chord('\\'), Some((0, 0x31)));
        assert_eq!(chord(':'), Some((2, 0x33)));
        assert_eq!(chord('`'), Some((0, 0x35)));
        assert_eq!(chord('/'), Some((0, 0x38)));
        assert_eq!(chord('?'), Some((2, 0x38)));
        assert_eq!(chord('é'), None);
    }

    #[test]
    fn no_code_twice() {
        let mut v: Vec<u16> = GROUPS.iter().flat_map(|g| g.keys).map(|k| k.0).collect();
        let n = v.len();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), n);
    }
}
