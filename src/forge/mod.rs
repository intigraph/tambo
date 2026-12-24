//! Published-release lookups, independent of the forge that hosts them.
//!
//! Release callers ask a [`ReleaseForge`] for a release, a tag's commit or an
//! asset's download URL. API endpoints, media types and URL layouts belong to
//! the implementations here; callers never build one or branch on a forge name.

mod github;

use anyhow::{bail, Result};

/// The forge every reviewed `owner/name` repository is published on today.
pub(crate) const DEFAULT_HOST: &str = "github.com";

/// A published release, as much of it as the updaters check.
#[derive(Debug, Clone)]
pub(crate) struct Release {
    pub(crate) tag_name: String,
    pub(crate) draft: bool,
    pub(crate) prerelease: bool,
    /// Asset file names, duplicates kept.
    pub(crate) assets: Vec<String>,
}

impl Release {
    /// Exactly one asset is named `name`.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.assets.iter().filter(|asset| *asset == name).count() == 1
    }
}

/// Read-only access to one forge's published releases. `repo` is `owner/name`;
/// callers validate repositories and tags before passing them.
pub(crate) trait ReleaseForge: Sync {
    /// The release the forge marks as latest.
    fn latest_release(&self, repo: &str) -> Result<Release>;
    /// The release published for exactly `tag`.
    fn tagged_release(&self, repo: &str, tag: &str) -> Result<Release>;
    /// The commit id `tag` resolves to, as the forge reports it.
    fn tag_commit(&self, repo: &str, tag: &str) -> Result<String>;
    /// Where `asset` of release `tag` is downloaded from.
    fn asset_url(&self, repo: &str, tag: &str, asset: &str) -> String;
}

/// The provider for `host`. A forge without an implementation is refused here,
/// before any request is made; it never falls back to another forge.
pub(crate) fn for_host(host: &str) -> Result<&'static dyn ReleaseForge> {
    match host {
        github::HOST => Ok(&github::PUBLIC),
        _ => bail!(
            "no release provider for forge {host:?}; supported: {}",
            github::HOST
        ),
    }
}

/// Offline providers for caller tests.
#[cfg(test)]
pub(crate) mod fixture {
    use super::*;

    /// Serves one release and one tag commit from memory.
    pub(crate) struct Supported {
        pub(crate) release: Release,
        pub(crate) commit: String,
    }

    impl Supported {
        pub(crate) fn new(tag: &str, assets: &[&str]) -> Self {
            Self {
                release: Release {
                    tag_name: tag.to_owned(),
                    draft: false,
                    prerelease: false,
                    assets: assets.iter().map(|name| (*name).to_owned()).collect(),
                },
                commit: "a".repeat(40),
            }
        }
    }

    impl ReleaseForge for Supported {
        fn latest_release(&self, _repo: &str) -> Result<Release> {
            Ok(self.release.clone())
        }
        fn tagged_release(&self, _repo: &str, tag: &str) -> Result<Release> {
            if tag != self.release.tag_name {
                bail!("fixture forge has no release {tag}");
            }
            Ok(self.release.clone())
        }
        fn tag_commit(&self, _repo: &str, _tag: &str) -> Result<String> {
            Ok(self.commit.clone())
        }
        fn asset_url(&self, repo: &str, tag: &str, asset: &str) -> String {
            format!("https://forge.invalid/{repo}/{tag}/{asset}")
        }
    }

    /// Refuses every lookup.
    pub(crate) struct Refused;

    pub(crate) const REFUSAL: &str = "fixture forge refuses release lookups";

    impl ReleaseForge for Refused {
        fn latest_release(&self, _repo: &str) -> Result<Release> {
            bail!(REFUSAL)
        }
        fn tagged_release(&self, _repo: &str, _tag: &str) -> Result<Release> {
            bail!(REFUSAL)
        }
        fn tag_commit(&self, _repo: &str, _tag: &str) -> Result<String> {
            bail!(REFUSAL)
        }
        fn asset_url(&self, _repo: &str, _tag: &str, _asset: &str) -> String {
            unreachable!("a refused lookup never reaches a download")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_forge_is_supported() {
        let forge = for_host(DEFAULT_HOST).unwrap();
        assert_eq!(
            forge.asset_url("owner/demo", "v1.2.3", "demo.tar.gz"),
            "https://github.com/owner/demo/releases/download/v1.2.3/demo.tar.gz"
        );
    }

    #[test]
    fn a_forge_without_a_provider_is_refused_by_name() {
        for host in ["codeberg.org", "gitlab.com", "github.com.evil.example", ""] {
            let Err(error) = for_host(host) else {
                panic!("{host:?} was accepted");
            };
            let message = error.to_string();
            assert!(message.contains(&format!("{host:?}")), "{message}");
            assert!(message.contains("supported: github.com"), "{message}");
        }
    }

    #[test]
    fn an_asset_must_be_present_exactly_once() {
        let release = fixture::Supported::new("v1.0.0", &["one", "two", "two"]).release;
        assert!(release.has("one"));
        assert!(!release.has("two"));
        assert!(!release.has("three"));
    }
}
