// SPDX-License-Identifier: GPL-3.0-or-later
//! Asks GitHub whether a newer OrgFin was published. The request says nothing
//! about the organization or the computer. Nothing is downloaded or installed.

use std::time::Duration;

use orgfin_app::common::{internal, rule};
use orgfin_app::Res;
use semver::Version;
use serde::{Deserialize, Serialize};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const RELEASES: &str = "https://api.github.com/repos/felexion/orgfin/releases?per_page=30";
/// Where OrgFin's own pages are: the download page and the documentation.
pub const PAGES: [&str; 3] = [
    "https://github.com/felexion/orgfin/",
    "https://felexion.github.io/orgfin/",
    // The National Privacy Commission, named in the legal pages.
    "https://privacy.gov.ph/",
];

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    published_at: Option<String>,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    /// The newest version published, or `None` when there is none yet.
    pub latest: Option<String>,
    pub published_on: Option<String>,
    /// What changed, as its authors wrote it.
    pub notes: String,
    pub newer: bool,
}

pub fn check() -> Res<Update> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .https_only(true)
        .user_agent("OrgFin")
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let text = agent
        .get(RELEASES)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut r| r.body_mut().read_to_string())
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => rule(format!(
                "GitHub answered with an error ({code}). Try again later."
            )),
            _ => rule("GitHub could not be reached. Check the internet connection and try again."),
        })?;
    newest(&text, env!("CARGO_PKG_VERSION"))
}

fn newest(releases: &str, current: &str) -> Res<Update> {
    let current = Version::parse(current).map_err(internal)?;
    let releases: Vec<Release> = serde_json::from_str(releases)
        .map_err(|_| rule("GitHub's answer could not be read. Try again later."))?;
    let latest = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| Some((Version::parse(r.tag_name.trim_start_matches('v')).ok()?, r)))
        // Test versions are offered only to someone already on one.
        .filter(|(v, _)| v.pre.is_empty() || !current.pre.is_empty())
        .max_by(|a, b| a.0.cmp(&b.0));
    Ok(match latest {
        None => Update {
            latest: None,
            published_on: None,
            notes: String::new(),
            newer: false,
        },
        Some((version, r)) => Update {
            newer: version > current,
            latest: Some(version.to_string()),
            published_on: r.published_at.map(|d| d.chars().take(10).collect()),
            notes: r.body.unwrap_or_default().chars().take(5000).collect(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = r#"[
        {"tag_name": "v0.3.0-alpha", "published_at": "2027-01-02T03:04:05Z", "body": "Fines", "draft": false},
        {"tag_name": "v0.2.0", "published_at": "2026-12-30T03:04:05Z", "body": null},
        {"tag_name": "nightly", "published_at": null, "body": null},
        {"tag_name": "v9.0.0", "published_at": null, "body": null, "draft": true}
    ]"#;

    #[test]
    fn nothing_published() {
        let u = newest("[]", "0.2.0-alpha").unwrap();
        assert_eq!((u.latest, u.newer), (None, false));
    }

    #[test]
    fn test_versions_are_for_testers() {
        let u = newest(TWO, "0.2.0-alpha").unwrap();
        assert_eq!(u.latest.as_deref(), Some("0.3.0-alpha"));
        assert_eq!(u.published_on.as_deref(), Some("2027-01-02"));
        assert!(u.newer);
        let u = newest(TWO, "0.2.0").unwrap();
        assert_eq!(u.latest.as_deref(), Some("0.2.0"));
        assert!(!u.newer);
        assert!(!newest(TWO, "0.4.0-alpha").unwrap().newer);
    }

    #[test]
    fn numbered_test_versions_follow_each_other() {
        let one =
            |tag: &str| format!(r#"[{{"tag_name": "{tag}", "published_at": null, "body": null}}]"#);
        let newer = |tag: &str, current: &str| newest(&one(tag), current).unwrap().newer;
        assert!(newer("v0.2.0-alpha.1", "0.2.0-alpha"));
        assert!(newer("v0.2.0-alpha.10", "0.2.0-alpha.2"));
        assert!(newer("v0.2.0", "0.2.0-alpha.10"));
        assert!(!newer("v0.2.0-alpha.1", "0.2.0-alpha.1"));
    }

    #[test]
    fn a_strange_answer_is_refused() {
        assert!(newest("<html>", "0.2.0").is_err());
    }

    /// `cargo test -p orgfin-desktop -- --ignored` with an internet connection.
    #[test]
    #[ignore = "uses the internet"]
    fn github_answers() {
        check().unwrap();
    }
}
