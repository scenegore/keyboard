//! Desktop shortcuts for what a keyboard cannot do by itself. The knob sends keys nothing else uses
//! (F14-F18); the desktop runs this program for them, so the window need not stay open.
use std::path::{Path, PathBuf};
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
        point_at(&exe, which)?;
    }
    let new = edit_list(&list, which, on);
    if new != list.trim() {
        run("gsettings", &["set", MEDIA_KEYS, "custom-keybindings", &new])?;
    }
    Ok(())
}

fn point_at(exe: &Path, which: &[Shortcut]) -> Result<(), String> {
    for s in which {
        let at = format!("{MEDIA_KEYS}.custom-keybinding:{FOLDER}{}/", s.id);
        // two layers: the desktop splits the command like a shell, gsettings reads a quoted string
        let quote = |s: &str| format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"));
        let command = format!("\"{}\" {}", exe.display(), s.args);
        for (k, v) in [("name", s.name), ("command", &command), ("binding", s.key)] {
            run("gsettings", &["set", &at, k, &quote(v)])?;
        }
    }
    Ok(())
}

/// The id is the window's app id, so the desktop can tell that they belong together.
fn entry(exe: &Path) -> String {
    let exe = exe.display().to_string().replace('\\', "\\\\\\\\").replace('"', "\\\\\"").replace('`', "\\\\`").replace('$', "\\\\$").replace('%', "%%");
    format!(
        "[Desktop Entry]\nType=Application\nName=Keyboard\nComment=Keys, knob and lights of the Yunzii AL66\nExec=\"{exe}\"\nIcon=al66-keyboard\nTerminal=false\nCategories=Settings;HardwareSettings;\nKeywords=AL66;Yunzii;keys;lights;macro;\nStartupWMClass=al66-keyboard\n"
    )
}

/// Written beside its place and then moved there, so a running copy is not disturbed.
fn put(at: &Path, content: &[u8], program: bool) -> Result<(), String> {
    let new = at.with_extension("new");
    let work = || {
        std::fs::create_dir_all(at.parent().unwrap())?;
        std::fs::write(&new, content)?;
        #[cfg(unix)]
        std::fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(if program { 0o755 } else { 0o644 }))?;
        std::fs::rename(&new, at)
    };
    let _ = program;
    work().map_err(|e| format!("{}: {e}", at.display()))
}

/// For this user only: a copy of the program, its icon and its place in the app menu.
pub fn install() -> Result<String, String> {
    if !cfg!(target_os = "linux") {
        return Err("Only needed on Linux.".into());
    }
    let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = var("HOME").ok_or("No home folder.")?;
    let data = var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    let exe = home.join(".local/bin/al66-keyboard");
    let here = std::env::current_exe().map_err(|e| e.to_string())?;
    if here != exe {
        put(&exe, &std::fs::read(&here).map_err(|e| e.to_string())?, true)?;
    }
    put(&data.join("icons/hicolor/scalable/apps/al66-keyboard.svg"), include_bytes!("../assets/icon.svg"), false)?;
    put(&data.join("applications/al66-keyboard.desktop"), entry(&exe).as_bytes(), false)?;
    if supported() {
        let list = run("gsettings", &["get", MEDIA_KEYS, "custom-keybindings"])?;
        for which in [VOLUME, BRIGHTNESS] {
            if which.iter().all(|s| list.contains(&format!("'{FOLDER}{}/'", s.id))) {
                point_at(&exe, which)?;
            }
        }
    }
    Ok(format!("Keyboard is in the app menu now. The program is {}", exe.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_entry_survives_odd_paths() {
        assert!(entry(Path::new("/home/a b/x")).contains("\nExec=\"/home/a b/x\"\n"));
        assert!(entry(Path::new("/100%/x")).contains("/100%%/x"));
        assert_eq!(entry(Path::new("/x")).lines().filter(|l| l.contains('=')).count(), 9);
    }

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
