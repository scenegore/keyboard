//! Desktop shortcuts for what a keyboard cannot do by itself. The knob sends keys nothing else uses
//! (F14-F18); the desktop runs this program for them, so the window need not stay open.
use std::process::Command;

pub struct Shortcut {
    id: &'static str,
    /// What the key is called once it reaches the desktop.
    key: &'static str,
    name: &'static str,
    args: &'static str,
}

pub const VOLUME: &[Shortcut] = &[
    Shortcut { id: "up", key: "XF86Launch5", name: "App volume up", args: "volume up" },
    Shortcut { id: "down", key: "XF86Launch6", name: "App volume down", args: "volume down" },
    Shortcut { id: "mute", key: "XF86Launch7", name: "App volume mute", args: "volume mute" },
];
pub const BRIGHTNESS: &[Shortcut] = &[
    Shortcut { id: "brighter", key: "XF86Launch8", name: "Screens brighter", args: "brightness up" },
    Shortcut { id: "dimmer", key: "XF86Launch9", name: "Screens dimmer", args: "brightness down" },
];

const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const FOLDER: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/al66-";

pub fn supported() -> bool {
    cfg!(target_os = "linux") && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("GNOME"))
}

pub fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// The shortcut list as gsettings prints it, with the given ones added or taken out.
fn edit_list(list: &str, which: &[Shortcut], on: bool) -> String {
    let ours: Vec<String> = which.iter().map(|b| format!("{FOLDER}{}/", b.id)).collect();
    let mut v: Vec<&str> = list.split('\'').skip(1).step_by(2).filter(|p| !ours.iter().any(|o| o == p)).collect();
    if on {
        v.extend(ours.iter().map(String::as_str));
    }
    if v.is_empty() { "@as []".into() } else { format!("[{}]", v.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", ")) }
}

/// Adds or removes shortcuts of ours. Leaves every other one alone.
pub fn connect(which: &[Shortcut], on: bool) -> Result<(), String> {
    let list = run("gsettings", &["get", MEDIA_KEYS, "custom-keybindings"])?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        for s in which {
            let at = format!("{MEDIA_KEYS}.custom-keybinding:{FOLDER}{}/", s.id);
            // two layers: the desktop splits the command like a shell, gsettings reads a quoted string
            let quote = |s: &str| format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"));
            let command = format!("\"{}\" {}", exe.display(), s.args);
            for (k, v) in [("name", s.name), ("command", &command), ("binding", s.key)] {
                run("gsettings", &["set", &at, k, &quote(v)])?;
            }
        }
    }
    let new = edit_list(&list, which, on);
    if new != list.trim() {
        run("gsettings", &["set", MEDIA_KEYS, "custom-keybindings", &new])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_shortcuts_stay() {
        let mine = "['/a/custom0/', '/a/custom1/']";
        let with = edit_list(mine, VOLUME, true);
        assert!(with.starts_with("['/a/custom0/', '/a/custom1/', '") && with.matches("al66-").count() == 3);
        let both = edit_list(&with, BRIGHTNESS, true);
        assert_eq!(both.matches("al66-").count(), 5);
        assert_eq!(edit_list(&both, BRIGHTNESS, false), with);
        assert_eq!(edit_list(&with, VOLUME, false), mine);
        assert_eq!(edit_list(&edit_list("@as []", VOLUME, true), VOLUME, false), "@as []");
    }
}
