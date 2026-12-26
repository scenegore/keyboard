//! Screen brightness for separate monitors (over their video cable, with ddcutil) and a laptop's own
//! panel. Monitors take a good part of a second per change, so quick turns are added up.
use crate::desktop::run;
use crate::profile::config_folder;
use std::io::Write;

pub const UP: u16 = 0x6c;
pub const DOWN: u16 = 0x6d;
const STEP: i32 = 5; // percent

/// Bus numbers of the monitors that answer.
fn monitors(detected: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut good = false;
    for l in detected.lines() {
        if !l.starts_with(' ') && !l.trim().is_empty() {
            good = l.starts_with("Display ");
        } else if let Some(bus) = l.trim().strip_prefix("I2C bus:").filter(|_| good) {
            v.extend(bus.trim().strip_prefix("/dev/i2c-").map(str::to_owned));
        }
    }
    v
}

fn panel(steps: i32) -> Option<()> {
    let on = std::fs::read_dir("/sys/class/drm").ok()?.flatten().any(|d| {
        d.file_name().to_string_lossy().contains("eDP") && std::fs::read_to_string(d.path().join("enabled")).is_ok_and(|s| s.trim() == "enabled")
    });
    if !on {
        return None;
    }
    let dir = std::fs::read_dir("/sys/class/backlight").ok()?.flatten().next()?;
    let read = |n: &str| std::fs::read_to_string(dir.path().join(n)).ok()?.trim().parse::<i32>().ok();
    let max = read("max_brightness")?;
    let new = (read("brightness")? + max * steps * STEP / 100).clamp(max / 100, max).to_string();
    let name = dir.file_name().to_string_lossy().into_owned();
    let session = "/org/freedesktop/login1/session/auto";
    run("busctl", &["call", "org.freedesktop.login1", session, "org.freedesktop.login1.Session", "SetBrightness", "ssu", "backlight", &name, &new]).ok()?;
    Some(())
}

fn net(pending: &str) -> i32 {
    pending.chars().map(|c| if c == '+' { 1 } else { -1 }).sum()
}

/// The `brightness` command. One process does the work; the others only leave their step for it.
pub fn act(what: &str) -> Result<(), String> {
    let sign = match what {
        "up" => "+",
        "down" => "-",
        _ => return Err("brightness up or down".into()),
    };
    let dir = config_folder().ok_or("No folder to work in.")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (pending, taken) = (dir.join("brightness.steps"), dir.join("brightness.taken"));
    let open = |p| std::fs::OpenOptions::new().create(true).append(true).open(p).map_err(|e| e.to_string());
    open(&pending)?.write_all(sign.as_bytes()).map_err(|e| e.to_string())?;

    let lock = open(&dir.join("brightness.lock"))?;
    // looked at again after letting go: a step may have come in at the last moment
    while pending.exists() && lock.try_lock().is_ok() {
        let buses = run("ddcutil", &["detect", "--brief"]).map(|d| monitors(&d));
        while std::fs::rename(&pending, &taken).is_ok() {
            let steps = net(&std::fs::read_to_string(&taken).unwrap_or_default());
            if steps == 0 {
                continue;
            }
            panel(steps);
            let (dir, by) = (if steps > 0 { "+" } else { "-" }, (steps.abs() * STEP).to_string());
            std::thread::scope(|s| {
                for bus in buses.iter().flatten() {
                    let by = &by;
                    s.spawn(move || run("ddcutil", &["--bus", bus, "--noverify", "setvcp", "10", dir, by]));
                }
            });
        }
        let _ = lock.unlock();
        buses?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_monitors_that_answer() {
        let s = "Invalid display\n   I2C bus:          /dev/i2c-4\n\nDisplay 1\n   I2C bus:          /dev/i2c-15\n   Monitor: X\n\nDisplay 2\n   I2C bus:  /dev/i2c-17\n";
        assert_eq!(monitors(s), ["15", "17"]);
        assert_eq!(net("+++-"), 2);
    }
}
