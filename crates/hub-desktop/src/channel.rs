//! Which release the hub is a build of, and so where its update comes from (decided 2026-12-08, "tag → next tag"):
//!
//! - **Rolling**: a build of the rolling release `latest` (`rolling.yml` sets `HUB_DESKTOP_BUILD`, the commit). Its
//!   update is the newest rolling build.
//! - **Tag**: a build of a tag release `vX.Y.Z` (`release.yml` sets `HUB_DESKTOP_RELEASE=1`). Its update is the newest
//!   published tag release with a higher version, never a lower one and never `latest`: whoever installed a tag
//!   chose a fixed state, and a jump to the rolling build would change the channel behind their back.
//! - **Local**: anything else (a build of a clone, also `cargo build --release`): it is offered nothing and never
//!   updates itself.
//!
//! What the hub is, it knows from how it was built, never from a request. A debug build may be told another channel by
//! `HUB_DESKTOP_CHANNEL` (the demo machine of the test sheets and the browser tests); a release build ignores it.

use serde::Serialize;

use crate::config::Env;

/// The variable a debug build takes its channel from: `rolling`, `tag` or `local`, exactly.
pub const VAR: &str = "HUB_DESKTOP_CHANNEL";

/// The release the hub is a build of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Rolling,
    Tag,
    Local,
}

impl Channel {
    /// The channel of a build from what its workflow set: the commit of a rolling build (`HUB_DESKTOP_BUILD`) and the
    /// mark of a tag release (`HUB_DESKTOP_RELEASE`, `1`). Exactly one of them, or it is a local build: a build that
    /// says both, or a mark of another form, is nothing anyone made on purpose.
    #[must_use]
    pub fn of_build(build: Option<&str>, release: Option<&str>) -> Self {
        let build = build.filter(|b| !b.is_empty());
        let release = release.filter(|r| !r.is_empty());
        match (build, release) {
            (Some(_), None) => Self::Rolling,
            (None, Some("1")) => Self::Tag,
            _ => Self::Local,
        }
    }

    /// The channel of this program.
    #[must_use]
    pub fn of_this_build() -> Self {
        Self::of_build(crate::BUILD, crate::RELEASE)
    }

    /// The channel of this program, unless a debug build is told another by [`VAR`].
    #[must_use]
    pub fn of(env: &Env) -> Self {
        let value = env.get(VAR).map(|v| v.to_string_lossy().into_owned());
        Self::from_value(
            value.as_deref(),
            cfg!(debug_assertions),
            Self::of_this_build(),
        )
    }

    /// `built`, or what `value` names if `debug` lets it count and it is a channel's name and nothing else.
    #[must_use]
    pub fn from_value(value: Option<&str>, debug: bool, built: Self) -> Self {
        if !debug {
            return built;
        }
        match value {
            Some("rolling") => Self::Rolling,
            Some("tag") => Self::Tag,
            Some("local") => Self::Local,
            _ => built,
        }
    }
}

/// A version `X.Y.Z` (the version of the crate, or a tag `vX.Y.Z`): numbers only, without a leading zero. A
/// pre-release (`1.0.0-rc.1`) or a build mark (`+abc`) is no version here: such a release is never offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl Version {
    /// `X.Y.Z` or `vX.Y.Z`, else `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.');
        let mut next = || {
            parts.next().filter(|p| {
                (1..=9).contains(&p.len())
                    && p.bytes().all(|b| b.is_ascii_digit())
                    && (p.len() == 1 || !p.starts_with('0'))
            })
        };
        let (major, minor, patch) = (next()?, next()?, next()?);
        if parts.next().is_some() {
            return None;
        }
        Some(Self(
            major.parse().ok()?,
            minor.parse().ok()?,
            patch.parse().ok()?,
        ))
    }
}

/// The tag (`vX.Y.Z`, as it was named) with the highest version above `own` among `tags`; tags of another form
/// (pre-releases, `latest`) are left out. `None`: there is no newer one, or `own` is no version.
#[must_use]
pub fn newest_tag_above<'a>(tags: impl IntoIterator<Item = &'a str>, own: &str) -> Option<String> {
    let own = Version::parse(own)?;
    tags.into_iter()
        .map(str::trim)
        .filter(|t| t.starts_with('v'))
        .filter_map(|t| Version::parse(t).map(|v| (v, t)))
        .filter(|(v, _)| *v > own)
        .max_by_key(|(v, _)| *v)
        .map(|(_, t)| t.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{newest_tag_above, Channel, Version};

    #[test]
    fn the_workflow_that_built_the_hub_names_its_channel() {
        assert_eq!(Channel::of_build(Some("abc1234"), None), Channel::Rolling);
        assert_eq!(Channel::of_build(None, Some("1")), Channel::Tag);
        assert_eq!(Channel::of_build(Some(""), Some("1")), Channel::Tag);
        // A local build, also one made with --release: no mark, no commit.
        assert_eq!(Channel::of_build(None, None), Channel::Local);
        assert_eq!(Channel::of_build(Some(""), Some("")), Channel::Local);
        // Both, or a mark of another form: nobody made that on purpose.
        assert_eq!(
            Channel::of_build(Some("abc1234"), Some("1")),
            Channel::Local
        );
        assert_eq!(Channel::of_build(None, Some("true")), Channel::Local);
        assert_eq!(Channel::of_build(None, Some("0")), Channel::Local);
    }

    /// A test is a local build: neither workflow variable is set when cargo builds it.
    #[test]
    fn a_build_of_the_tests_is_a_local_build() {
        assert_eq!(Channel::of_this_build(), Channel::Local);
    }

    #[test]
    fn only_a_debug_build_takes_another_channel_and_only_by_its_name() {
        for (value, channel) in [
            ("rolling", Channel::Rolling),
            ("tag", Channel::Tag),
            ("local", Channel::Local),
        ] {
            assert_eq!(
                Channel::from_value(Some(value), true, Channel::Rolling),
                channel
            );
            // A release build is what it was built as.
            assert_eq!(
                Channel::from_value(Some(value), false, Channel::Local),
                Channel::Local
            );
        }
        for value in [
            None,
            Some(""),
            Some("Tag"),
            Some("tag "),
            Some("stable"),
            Some("latest"),
        ] {
            assert_eq!(
                Channel::from_value(value, true, Channel::Local),
                Channel::Local,
                "{value:?}"
            );
        }
    }

    #[test]
    fn a_version_is_three_plain_numbers() {
        assert_eq!(Version::parse("0.1.0"), Some(Version(0, 1, 0)));
        assert_eq!(Version::parse("v10.20.30"), Some(Version(10, 20, 30)));
        for text in [
            "",
            "v",
            "1",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.02.3",
            "v1.2.3-rc.1",
            "1.2.3+abc",
            "latest",
            "vv1.2.3",
            "1..3",
            " 1.2.3",
            "1.2.x",
            "1234567890.0.0",
        ] {
            assert_eq!(Version::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn the_newest_tag_above_the_own_version_is_offered_and_only_one_above_it() {
        let tags = [
            "v0.9.0",
            "v0.10.0",
            "v0.2.0",
            "latest",
            "v0.11.0-rc.1",
            "v0.1.0",
        ];
        // Numbers, not text: 0.10.0 is above 0.9.0.
        assert_eq!(newest_tag_above(tags, "0.1.0").as_deref(), Some("v0.10.0"));
        assert_eq!(newest_tag_above(tags, "0.9.0").as_deref(), Some("v0.10.0"));
        // The newest one runs already, or a newer one than any release: nothing (never back).
        assert_eq!(newest_tag_above(tags, "0.10.0"), None);
        assert_eq!(newest_tag_above(tags, "1.0.0"), None);
        // A pre-release alone is no update.
        assert_eq!(newest_tag_above(["v0.2.0-rc.1"], "0.1.0"), None);
        // A tag without its `v` is no tag of the release workflow.
        assert_eq!(newest_tag_above(["0.2.0"], "0.1.0"), None);
        assert_eq!(newest_tag_above(["v0.2.0"], "not a version"), None);
        assert_eq!(newest_tag_above([], "0.1.0"), None);
    }
}
