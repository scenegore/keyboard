//! Whether GitHub has a newer version of this app. One plain request at start, with nothing about the user in it.
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/scenegore/keyboard/releases/latest";
const PAGE: &str = "https://github.com/scenegore/keyboard/releases/latest";

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
}

/// "v1.2" and "1.2.0" are the same; anything else that is not numbers is no version.
fn parse(v: &str) -> Option<[u32; 3]> {
    let mut out = [0; 3];
    let v = v.strip_prefix('v').unwrap_or(v);
    if v.split('.').count() > 3 {
        return None;
    }
    for (o, p) in out.iter_mut().zip(v.split('.')) {
        *o = p.parse().ok()?;
    }
    Some(out)
}

fn newer(tag: &str, here: &str) -> Option<String> {
    let there = parse(tag)?;
    (there > parse(here)?).then(|| tag.trim_start_matches('v').to_owned())
}

fn latest(url: &str) -> Option<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).user_agent("keyboard-app").build().into();
    let text = agent.get(url).call().ok()?.body_mut().read_to_string().ok()?;
    newer(&serde_json::from_str::<Release>(&text).ok()?.tag_name, env!("CARGO_PKG_VERSION"))
}

/// Stays silent when offline or when there is nothing new.
pub fn look(wake: impl Fn() + Send + 'static) -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        if let Some(v) = latest(LATEST) {
            let _ = tx.send(v);
            wake();
        }
    });
    rx
}

/// Always our own page, whatever the answer said.
pub fn open_page() {
    #[cfg(target_os = "linux")]
    let mut c = std::process::Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut c = std::process::Command::new("open");
    #[cfg(windows)]
    let mut c = {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    std::thread::spawn(move || c.arg(PAGE).status());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_versions_count() {
        assert_eq!(newer("v1.1", "1.0.0").as_deref(), Some("1.1"));
        assert_eq!(newer("v1.10.0", "1.9.3").as_deref(), Some("1.10.0"));
        for same_or_worse in ["v1.0", "1.0.0", "v0.9", "nightly", "", "v1.2.3.4", "v2-beta"] {
            assert_eq!(newer(same_or_worse, "1.0.0"), None, "{same_or_worse}");
        }
    }

    #[test]
    #[ignore = "asks GitHub"]
    fn hears_of_a_release() {
        assert!(latest("https://api.github.com/repos/BurntSushi/ripgrep/releases/latest").is_some());
    }
}
