//! GitHub's release API and download layout.

use anyhow::{Context, Result};
use serde::Deserialize;

use super::{Release, ReleaseForge};

pub(super) const HOST: &str = "github.com";

/// github.com, read through curl.
pub(super) static PUBLIC: GitHub = GitHub { fetch: curl };

pub(super) struct GitHub {
    /// GET an API URL and return its body.
    fetch: fn(&str) -> Result<String>,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
}

impl GitHub {
    fn api(&self, repo: &str, endpoint: &str) -> Result<String> {
        (self.fetch)(&format!("https://api.github.com/repos/{repo}/{endpoint}"))
    }

    fn release(&self, repo: &str, endpoint: &str) -> Result<Release> {
        let raw = self.api(repo, endpoint)?;
        let release: ApiRelease = serde_json::from_str(&raw).context("parse published release")?;
        Ok(Release {
            tag_name: release.tag_name,
            draft: release.draft,
            prerelease: release.prerelease,
            assets: release.assets.into_iter().map(|a| a.name).collect(),
        })
    }
}

impl ReleaseForge for GitHub {
    fn latest_release(&self, repo: &str) -> Result<Release> {
        self.release(repo, "releases/latest")
    }

    fn tagged_release(&self, repo: &str, tag: &str) -> Result<Release> {
        self.release(repo, &format!("releases/tags/{tag}"))
    }

    fn tag_commit(&self, repo: &str, tag: &str) -> Result<String> {
        let raw = self.api(repo, &format!("commits/{tag}"))?;
        let value: serde_json::Value = serde_json::from_str(&raw).context("parse tag commit")?;
        let sha = value
            .get("sha")
            .and_then(serde_json::Value::as_str)
            .context("tag commit has no sha")?;
        Ok(sha.to_owned())
    }

    fn asset_url(&self, repo: &str, tag: &str, asset: &str) -> String {
        format!("https://{HOST}/{repo}/releases/download/{tag}/{asset}")
    }
}

/// curl arguments for a GitHub release-metadata GET. GitHub answers a renamed or
/// transferred repository with `301 Moved Permanently` and a JSON body, which
/// `--fail` does not reject; without `--location` that body was parsed as the
/// release and failed with "missing field `tag_name`". Follow a bounded number of
/// HTTPS-only redirects so a rename never strands an installed updater again.
fn curl_args(url: &str) -> [&str; 15] {
    [
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--max-redirs",
        "3",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-time",
        "30",
        "-H",
        "Accept: application/vnd.github+json",
        url,
    ]
}

fn curl(url: &str) -> Result<String> {
    crate::release_update::text("curl", &curl_args(url))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::bail;

    /// Answers only the exact API URLs the updaters used before the provider
    /// existed, so a changed endpoint fails here rather than on the network.
    fn canned(url: &str) -> Result<String> {
        let release = |tag: &str| {
            format!(
                r#"{{"tag_name":"{tag}","draft":false,"prerelease":true,"assets":[{{"name":"a"}},{{"name":"b"}}],"extra":1}}"#
            )
        };
        Ok(match url {
            "https://api.github.com/repos/owner/demo/releases/latest" => release("v2.0.0"),
            "https://api.github.com/repos/owner/demo/releases/tags/v1.0.0" => release("v1.0.0"),
            "https://api.github.com/repos/owner/demo/commits/v1.0.0" => r#"{"sha":"abc"}"#.into(),
            "https://api.github.com/repos/owner/moved/releases/latest"
            | "https://api.github.com/repos/owner/moved/commits/v1.0.0" => {
                r#"{"message":"Moved Permanently"}"#.into()
            }
            _ => bail!("unexpected request {url}"),
        })
    }

    const OFFLINE: GitHub = GitHub { fetch: canned };

    #[test]
    fn lookups_use_the_documented_endpoints() {
        let latest = OFFLINE.latest_release("owner/demo").unwrap();
        assert_eq!(latest.tag_name, "v2.0.0");
        assert!(latest.prerelease && !latest.draft);
        assert_eq!(latest.assets, ["a", "b"]);
        let tagged = OFFLINE.tagged_release("owner/demo", "v1.0.0").unwrap();
        assert_eq!(tagged.tag_name, "v1.0.0");
        assert_eq!(OFFLINE.tag_commit("owner/demo", "v1.0.0").unwrap(), "abc");
    }

    #[test]
    fn an_unusable_answer_is_an_error() {
        let release = OFFLINE.latest_release("owner/moved").unwrap_err();
        assert_eq!(release.to_string(), "parse published release");
        let commit = OFFLINE.tag_commit("owner/moved", "v1.0.0").unwrap_err();
        assert_eq!(commit.to_string(), "tag commit has no sha");
        assert!(OFFLINE.tagged_release("owner/demo", "v9.9.9").is_err());
    }

    #[test]
    fn metadata_requests_follow_bounded_https_redirects() {
        let url = "https://api.github.com/repos/scbrown/tambo/releases/latest";
        let args = curl_args(url);
        for flag in ["--location", "--fail", "--max-redirs"] {
            assert!(args.contains(&flag), "{flag}");
        }
        let redir = args.iter().position(|a| *a == "--proto-redir").unwrap();
        assert_eq!(args[redir + 1], "=https");
        assert_eq!(args.last(), Some(&url));
    }
}
