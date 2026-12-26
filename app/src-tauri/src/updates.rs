// SPDX-License-Identifier: GPL-3.0-or-later
//! Asks GitHub whether a newer OrgFin was published. The request says nothing
//! about the organization or the computer. When someone chooses to install it,
//! the update is downloaded from the same release, and installed only if it was
//! signed with the project's update key.

use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use orgfin_app::common::{internal, rule};
use orgfin_app::{backup, enrollment, semesters, AppError, Res};
use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::utils::config::BundleType;
use tauri::utils::platform::bundle_type;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::{vault, Shell};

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
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
}

/// Lists the signed files of a release, for the updater.
const MANIFEST: &str = "latest.json";

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    /// The newest version published, or `None` when there is none yet.
    pub latest: Option<String>,
    pub published_on: Option<String>,
    /// What changed, as its authors wrote it.
    pub notes: String,
    pub newer: bool,
    /// OrgFin can install it by itself, after asking.
    pub can_install: bool,
}

fn releases() -> Res<String> {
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
    agent
        .get(RELEASES)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut r| r.body_mut().read_to_string())
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => rule(format!(
                "GitHub answered with an error ({code}). Try again later."
            )),
            _ => rule("GitHub could not be reached. Check the internet connection and try again."),
        })
}

pub fn check(app: &AppHandle) -> Res<Update> {
    let mut found = newest(&releases()?, env!("CARGO_PKG_VERSION"))?;
    found.can_install &= installs_itself(app);
    Ok(found)
}

/// Whether this copy can replace itself: it was built with the public half of
/// the update key, and came from an installer that the updater can run. A
/// `.deb` belongs to the system's own package manager.
fn installs_itself(app: &AppHandle) -> bool {
    let key = &app.config().plugins.0;
    let key = key.get("updater").and_then(|u| u.get("pubkey"));
    key.and_then(|k| k.as_str()).is_some_and(|k| !k.is_empty())
        && matches!(
            bundle_type(),
            Some(BundleType::Nsis | BundleType::AppImage | BundleType::App)
        )
}

/// How much of the update has arrived.
#[derive(Clone, Serialize)]
pub struct Progress {
    received: usize,
    total: Option<u64>,
}

/// Refuses while money is being collected.
fn no_session(conn: &rusqlite::Connection) -> Res<()> {
    if enrollment::in_session(conn)? {
        return Err(rule(
            "An enrollment session has not ended. End it first, then update.",
        ));
    }
    Ok(())
}

/// Downloads `version`, checks its signature, backs up the books and installs
/// it. OrgFin then closes and opens again, so this returns only on failure.
pub async fn install(app: AppHandle, version: String, progress: Channel<Progress>) -> Res<()> {
    let version = Version::parse(&version).map_err(internal)?;
    let shell = app.state::<Shell>();
    if !installs_itself(&app) {
        return Err(rule(
            "This copy of OrgFin can't update itself. Use the download page.",
        ));
    }
    crate::commands::with(&shell, |c| no_session(c))?;
    if vault::load(&shell.store)?.is_none() {
        return Err(rule(
            "Set the backup passphrase first, on the Backup page. OrgFin backs up the books before it updates.",
        ));
    }
    let wanted = version.clone();
    let update = app
        .updater_builder()
        .endpoints(vec![manifest(&version)?])
        .map_err(internal)?
        .timeout(Duration::from_secs(20))
        // Exactly the version that was shown, and never an older one.
        .version_comparator(move |current, found| {
            found.version == wanted && found.version > current
        })
        .build()
        .map_err(internal)?
        .check()
        .await
        .map_err(failed)?
        .ok_or_else(|| rule("This version can't be installed from here. Use the download page."))?;
    let mut received = 0;
    let file = update
        .download(
            |size, total| {
                received += size;
                let _ = progress.send(Progress { received, total });
            },
            || (),
        )
        .await
        .map_err(failed)?;

    // Nothing can be recorded from here until the new version starts.
    let mut books = crate::commands::unlocked(&shell)?;
    let conn = books
        .conn
        .as_mut()
        .ok_or_else(|| rule("The books are not open."))?;
    no_session(conn)?;
    let passphrase = vault::load(&shell.store)?.ok_or_else(|| rule("The passphrase is gone."))?;
    semesters::printing(conn, |c| {
        backup::create_automatic(c, &shell.store, &passphrase, "before-update")
    })?;
    // On Windows this ends OrgFin, and the installer opens the new version.
    update.install(file).map_err(failed)?;
    shell.unlocked.store(false, Relaxed);
    drop(books);
    app.request_restart();
    Ok(())
}

fn manifest(version: &Version) -> Res<tauri::Url> {
    // Only a development build can be pointed at a test release.
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("ORGFIN_UPDATE_URL") {
        return url.parse().map_err(internal);
    }
    format!("https://github.com/felexion/orgfin/releases/download/v{version}/{MANIFEST}")
        .parse()
        .map_err(internal)
}

fn failed(e: tauri_plugin_updater::Error) -> AppError {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Minisign(_)
        | E::Base64(_)
        | E::SignatureUtf8(_)
        | E::SignedVersionMismatch { .. }
        | E::MissingSignedVersion => rule(
            "The update was not signed by OrgFin's makers, so it was not installed. Report this.",
        ),
        E::Reqwest(_) | E::Network(_) | E::ReleaseNotFound => {
            rule("The update could not be downloaded. Check the internet connection and try again.")
        }
        e => rule(format!("The update was not installed. {e}")),
    }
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
            can_install: false,
        },
        Some((version, r)) => Update {
            newer: version > current,
            can_install: version > current && r.assets.iter().any(|a| a.name == MANIFEST),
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
    fn only_a_release_with_signed_files_installs_itself() {
        let one = |assets: &str| {
            format!(
                r#"[{{"tag_name": "v0.4.0", "published_at": null, "body": null, "assets": [{assets}]}}]"#
            )
        };
        let can = |assets: &str, current: &str| newest(&one(assets), current).unwrap().can_install;
        assert!(can(r#"{"name": "latest.json"}"#, "0.3.0"));
        assert!(!can(r#"{"name": "OrgFin_0.4.0_x64-setup.exe"}"#, "0.3.0"));
        assert!(!can(r#"{"name": "latest.json"}"#, "0.4.0"));
    }

    #[test]
    fn a_strange_answer_is_refused() {
        assert!(newest("<html>", "0.2.0").is_err());
    }

    /// `cargo test -p orgfin-desktop -- --ignored` with an internet connection.
    #[test]
    #[ignore = "uses the internet"]
    fn github_answers() {
        newest(&releases().unwrap(), "0.2.0-alpha").unwrap();
    }
}
