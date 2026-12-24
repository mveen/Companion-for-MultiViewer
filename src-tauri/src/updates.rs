//! Looks for a newer version of Companion, at the request of the settings window. With test
//! versions switched on it also looks at a second address, and the higher version wins.
//! Downloading, checking the signature and installing is done by Tauri's updater itself.

use serde::Serialize;
use std::time::Duration;
use tauri::{Manager, ResourceId, Url, Webview};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Always the newest test version. `tools/release.mjs` puts it there; the addresses for normal
/// versions are in `tauri.conf.json`. A download needs the same signature either way.
const TEST_VERSIONS: &str =
    "https://github.com/mveen/Companion-for-MultiViewer/releases/download/test-channel/latest.json";

/// Per address, so a slow network never leaves "Checking…" on screen.
const TIMEOUT: Duration = Duration::from_secs(20);

/// What the page needs to show the update and to have it installed.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "FoundUpdate"))]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// How the page names this update when it asks Tauri's updater to install it.
    rid: ResourceId,
    current_version: String,
    version: String,
    body: Option<String>,
    #[cfg_attr(test, ts(type = "Record<string, unknown>"))]
    raw_json: serde_json::Value,
    /// It is a test version, and there is no normal version that is as new.
    test: bool,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "UpdateAnswer"))]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    update: Option<Found>,
    /// Test versions were asked for, but that address gave nothing usable.
    test_failed: bool,
}

/// Looks for a newer version than the one that is running.
#[tauri::command]
pub async fn look_for_update(webview: Webview, test_versions: bool) -> Result<Answer, String> {
    let test = async { if test_versions { Some(ask(&webview, Some(TEST_VERSIONS)).await) } else { None } };
    let (normal, test) = tokio::join!(ask(&webview, None), test);
    let choice = choose(normal, test, |update| &update.version)?;
    let update = choice.update.map(|(update, test)| Found {
        current_version: update.current_version.clone(),
        version: update.version.clone(),
        body: update.body.clone(),
        raw_json: update.raw_json.clone(),
        test,
        rid: webview.resources_table().add(update),
    });
    Ok(Answer { update, test_failed: choice.test_failed })
}

/// Asks one address, or the ones in `tauri.conf.json`. `None`: nothing newer there.
async fn ask(webview: &Webview, address: Option<&str>) -> Result<Option<Update>, String> {
    let mut updater = webview.updater_builder().timeout(TIMEOUT);
    if let Some(address) = address {
        let url = Url::parse(address).map_err(|e| e.to_string())?;
        updater = updater.endpoints(vec![url]).map_err(|e| e.to_string())?;
    }
    updater.build().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())
}

#[derive(Debug, PartialEq)]
struct Choice<T> {
    /// With whether it is a test version.
    update: Option<(T, bool)>,
    test_failed: bool,
}

/// Which update to offer. `test` is `None` when test versions are off. One address that fails
/// never hides what the other one found; only when the normal one fails and nothing was found
/// is that an error, because then nobody knows whether this is the newest version.
fn choose<T>(
    normal: Result<Option<T>, String>,
    test: Option<Result<Option<T>, String>>,
    version: impl Fn(&T) -> &str,
) -> Result<Choice<T>, String> {
    let test_failed = matches!(test, Some(Err(_)));
    let test = test.and_then(Result::ok).flatten();
    let update = match (normal, test) {
        (Ok(Some(normal)), Some(test)) if numbers(version(&test)) > numbers(version(&normal)) => Some((test, true)),
        (Ok(Some(normal)), _) => Some((normal, false)),
        (_, Some(test)) => Some((test, true)),
        (Ok(None), None) => None,
        (Err(e), None) => return Err(e),
    };
    Ok(Choice { update, test_failed })
}

/// "0.1.402" as numbers, to compare: build 1000 is newer than build 999. `None`, for anything
/// else, is lower than every version.
fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    type Found = Result<Option<&'static str>, String>;

    fn offered(normal: Found, test: Option<Found>) -> Result<Choice<&'static str>, String> {
        choose(normal, test, |v| v)
    }

    fn choice(update: Option<(&'static str, bool)>) -> Result<Choice<&'static str>, String> {
        Ok(Choice { update, test_failed: false })
    }

    #[test]
    fn without_test_versions_only_the_normal_one_counts() {
        assert_eq!(offered(Ok(Some("0.1.410")), None), choice(Some(("0.1.410", false))));
        assert_eq!(offered(Ok(None), None), choice(None));
        assert_eq!(offered(Err("offline".into()), None), Err("offline".into()));
    }

    #[test]
    fn the_higher_version_wins_whichever_it_is() {
        assert_eq!(offered(Ok(Some("0.1.999")), Some(Ok(Some("0.1.1000")))), choice(Some(("0.1.1000", true))));
        assert_eq!(offered(Ok(Some("0.1.1000")), Some(Ok(Some("0.1.999")))), choice(Some(("0.1.1000", false))));
        assert_eq!(offered(Ok(Some("0.2.1")), Some(Ok(Some("0.1.999")))), choice(Some(("0.2.1", false))));
    }

    #[test]
    fn a_test_version_that_became_the_normal_one_is_offered_as_normal() {
        assert_eq!(offered(Ok(Some("0.1.410")), Some(Ok(Some("0.1.410")))), choice(Some(("0.1.410", false))));
    }

    #[test]
    fn one_failing_address_does_not_hide_the_other() {
        let failed = || Err("offline".to_string());
        let found = |update| Ok(Choice { update, test_failed: true });
        assert_eq!(offered(Ok(Some("0.1.410")), Some(failed())), found(Some(("0.1.410", false))));
        assert_eq!(offered(Ok(None), Some(failed())), found(None));
        assert_eq!(offered(failed(), Some(Ok(Some("0.1.411")))), choice(Some(("0.1.411", true))));
        assert_eq!(offered(failed(), Some(Ok(None))), Err("offline".into()));
    }

    #[test]
    fn an_unreadable_version_is_never_higher() {
        assert_eq!(offered(Ok(Some("0.1.410")), Some(Ok(Some("newest")))), choice(Some(("0.1.410", false))));
    }
}
