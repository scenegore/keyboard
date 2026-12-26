//! Profiles: named copies of everything the keyboard stores, as JSON files.
use crate::board::SIZE;
use crate::device::Light;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Later firmware only added to the end; what an older profile lacks stays as it is.
const OLDEST: usize = 1192;

#[derive(Serialize, Deserialize)]
struct File {
    version: u8,
    light: [u8; 4],
    image: Vec<u8>,
}

pub fn config_folder() -> Option<PathBuf> {
    let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    base.map(|b| b.join("al66-keyboard"))
}

fn folder() -> Option<PathBuf> {
    config_folder().map(|f| f.join("profiles"))
}

/// A name that is safe as a file name everywhere.
pub fn clean(name: &str) -> String {
    let s: String = name.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(40).collect();
    s.trim().to_owned()
}

pub fn list() -> Vec<String> {
    let mut v: Vec<String> = folder()
        .and_then(|f| std::fs::read_dir(f).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned()))
        .collect();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

pub fn encode(light: Light, image: &[u8]) -> String {
    let f = File { version: 1, light: [light.effect, light.brightness, light.speed, light.color], image: image.to_vec() };
    serde_json::to_string(&f).expect("plain numbers")
}

pub fn decode(s: &str) -> Result<(Light, Vec<u8>), String> {
    let f: File = serde_json::from_str(s).map_err(|_| "That profile can't be read.")?;
    if f.version != 1 || !(OLDEST..=SIZE).contains(&f.image.len()) {
        return Err("That profile is from another version.".into());
    }
    let [effect, brightness, speed, color] = f.light;
    Ok((Light { effect, brightness, speed, color }, f.image))
}

/// The settings from just before an update, until they are back on the keyboard.
fn waiting() -> Option<PathBuf> {
    config_folder().map(|f| f.join("before-update.json"))
}

pub fn set_waiting(settings: Option<&(Light, Vec<u8>)>) -> Result<(), String> {
    let path = waiting().ok_or("No folder to save in.")?;
    match settings {
        Some((light, image)) => std::fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| std::fs::write(path, encode(*light, image)))
            .map_err(|e| format!("Your settings couldn't be saved first: {e}")),
        None => {
            let _ = std::fs::remove_file(path);
            Ok(())
        }
    }
}

pub fn get_waiting() -> Option<(Light, Vec<u8>)> {
    decode(&std::fs::read_to_string(waiting()?).ok()?).ok()
}

pub fn save(name: &str, light: Light, image: &[u8]) -> Result<(), String> {
    let dir = folder().ok_or("No folder to save in.")?;
    std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(dir.join(format!("{name}.json")), encode(light, image)))
        .map_err(|e| format!("Couldn't save: {e}"))
}

pub fn load(name: &str) -> Result<(Light, Vec<u8>), String> {
    let dir = folder().ok_or("No folder to read from.")?;
    decode(&std::fs::read_to_string(dir.join(format!("{name}.json"))).map_err(|e| format!("Couldn't open: {e}"))?)
}

pub fn delete(name: &str) -> Result<(), String> {
    let dir = folder().ok_or("No folder.")?;
    std::fs::remove_file(dir.join(format!("{name}.json"))).map_err(|e| format!("Couldn't delete: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_bad_files() {
        let l = Light { effect: 5, brightness: 4, speed: 1, color: 9 };
        let image: Vec<u8> = (0..SIZE).map(|i| i as u8).collect();
        assert_eq!(decode(&encode(l, &image)), Ok((l, image.clone())));
        assert_eq!(decode(&encode(l, &image[..1192])).unwrap().1.len(), 1192);
        assert!(decode(&encode(l, &[1, 2])).is_err());
        assert!(decode("{").is_err());
        assert_eq!(clean("../a/b: Work 1 "), "ab Work 1");
    }
}
