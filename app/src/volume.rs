//! Volume of chosen programs only.
use crate::desktop::run;
use crate::profile::config_folder;
use serde_json::Value;

pub const UP: u16 = 0x69;
pub const DOWN: u16 = 0x6a;
pub const MUTE: u16 = 0x6b;

pub fn chosen() -> Vec<String> {
    config_folder()
        .and_then(|f| std::fs::read_to_string(f.join("volume.json")).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn choose(apps: &[String]) -> Result<(), String> {
    let dir = config_folder().ok_or("No folder to save in.")?;
    std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(dir.join("volume.json"), serde_json::to_string(apps).expect("plain text")))
        .map_err(|e| format!("Couldn't save: {e}"))
}

/// Programs with a sound stream open: name and stream number.
fn streams(dump: &str) -> Vec<(String, u64)> {
    let Ok(Value::Array(all)) = serde_json::from_str(dump) else { return Vec::new() };
    all.iter()
        .filter_map(|o| {
            let p = &o["info"]["props"];
            if p["media.class"] != "Stream/Output/Audio" {
                return None;
            }
            let name = ["application.name", "application.process.binary", "node.name"].iter().find_map(|k| p[*k].as_str())?;
            Some((name.to_owned(), o["id"].as_u64()?))
        })
        .collect()
}

pub fn playing() -> Vec<String> {
    let mut v: Vec<String> = run("pw-dump", &[]).map(|d| streams(&d)).unwrap_or_default().into_iter().map(|s| s.0).collect();
    v.sort();
    v.dedup();
    v
}

/// The `volume` command.
pub fn act(what: &str) -> Result<(), String> {
    let apps = chosen();
    for (_, id) in streams(&run("pw-dump", &[])?).into_iter().filter(|(n, _)| apps.contains(n)) {
        let id = id.to_string();
        match what {
            "up" => run("wpctl", &["set-volume", "-l", "1.0", &id, "4%+"])?,
            "down" => run("wpctl", &["set-volume", &id, "4%-"])?,
            "mute" => run("wpctl", &["set-mute", &id, "toggle"])?,
            _ => return Err("volume up, down or mute".into()),
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_programs() {
        let dump = r#"[{"id":7,"info":{"props":{"media.class":"Stream/Output/Audio","application.name":"Spotify"}}},
            {"id":8,"info":{"props":{"media.class":"Stream/Input/Audio","application.name":"Mic"}}},
            {"id":9,"info":{"props":{"media.class":"Stream/Output/Audio","node.name":"mpv"}}},{"id":10}]"#;
        assert_eq!(streams(dump), [("Spotify".into(), 7), ("mpv".into(), 9)]);
    }
}
