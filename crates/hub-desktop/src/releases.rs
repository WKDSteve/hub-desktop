//! Where the page asks for rolling releases (the update badge, `ui/src/lib/updates.ts`): GitHub, and in a debug build
//! that is told so by `HUB_DESKTOP_RELEASES_ORIGIN` a fake on loopback, the demo machine of the test sheets
//! (`ui/e2e/demo.ts`). The hub never asks itself; it names the origin to the page (`releases` of
//! `GET /api/hub/updates`) and allows it in the `connect-src` of its pages, and the page takes no other.
//!
//! A release build ignores the variable whatever it says: the badge of a person's hub only ever asks GitHub.

use crate::config::Env;

/// GitHub's API, the origin of the real rolling releases.
pub const GITHUB: &str = "https://api.github.com";

/// The variable a debug build takes a fake from: `http://127.0.0.1:<port>`, exactly.
pub const VAR: &str = "HUB_DESKTOP_RELEASES_ORIGIN";

/// Where the page asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Releases {
    /// GitHub (every release build, and a debug build without the variable).
    Github,
    /// A fake on this port of `127.0.0.1` (a debug build with the variable).
    Fake(u16),
}

impl Releases {
    /// From the environment of the hub: the variable counts in a debug build only.
    #[must_use]
    pub fn of(env: &Env) -> Self {
        let value = env.get(VAR).map(|v| v.to_string_lossy().into_owned());
        Self::from_value(value.as_deref(), cfg!(debug_assertions))
    }

    /// The origin `value` names, if `debug` lets it count and it is `http://127.0.0.1:<port>` and nothing else (no
    /// path, no other host, no leading zero, port 1 to 65535). Anything else is GitHub.
    #[must_use]
    pub fn from_value(value: Option<&str>, debug: bool) -> Self {
        if !debug {
            return Self::Github;
        }
        let port = value
            .and_then(|v| v.strip_prefix("http://127.0.0.1:"))
            .filter(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|p| {
                p.parse::<u16>()
                    .ok()
                    .filter(|n| *n > 0 && n.to_string() == p)
            });
        port.map_or(Self::Github, Self::Fake)
    }

    /// The origin as the page and the `connect-src` name it.
    #[must_use]
    pub fn origin(self) -> String {
        match self {
            Self::Github => GITHUB.to_owned(),
            Self::Fake(port) => format!("http://127.0.0.1:{port}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Releases;

    #[test]
    fn a_debug_build_takes_a_fake_on_loopback_and_nothing_else() {
        assert_eq!(
            Releases::from_value(Some("http://127.0.0.1:4711"), true),
            Releases::Fake(4711)
        );
        assert_eq!(
            Releases::from_value(Some("http://127.0.0.1:65535"), true),
            Releases::Fake(65535)
        );
        for value in [
            None,
            Some(""),
            Some("https://api.github.com"),
            Some("http://127.0.0.1"),
            Some("http://127.0.0.1:"),
            Some("http://127.0.0.1:0"),
            Some("http://127.0.0.1:04711"),
            Some("http://127.0.0.1:65536"),
            Some("http://127.0.0.1:4711/"),
            Some("http://127.0.0.1:4711/repos"),
            Some("https://127.0.0.1:4711"),
            Some("http://localhost:4711"),
            Some("http://127.0.0.2:4711"),
            Some("http://[::1]:4711"),
            Some("http://127.0.0.1:47 11"),
            Some("https://evil.example.com"),
        ] {
            assert_eq!(
                Releases::from_value(value, true),
                Releases::Github,
                "{value:?}"
            );
        }
    }

    #[test]
    fn a_release_build_ignores_the_variable() {
        assert_eq!(
            Releases::from_value(Some("http://127.0.0.1:4711"), false),
            Releases::Github
        );
    }

    #[test]
    fn the_origin_is_the_one_the_page_takes() {
        assert_eq!(Releases::Github.origin(), "https://api.github.com");
        assert_eq!(Releases::Fake(4711).origin(), "http://127.0.0.1:4711");
    }
}
