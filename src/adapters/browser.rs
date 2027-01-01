//! Opens one of the user's local sites. A native SDL app cannot render web pages, so on the TV
//! the site opens in its own small web app when one is installed (`tools/site-apps.mjs`), and
//! in LG's web browser otherwise (CouchDash keeps running behind either); on a desktop it opens
//! in the default browser.
use crate::core::config::local_url;

/// Opens `url` in the site's own app if the TV has it, else in the browser.
#[cfg(feature = "webos")]
pub fn open_site(name: &str, url: &str) -> Result<(), String> {
    let url = local_url(url).map_err(str::to_owned)?;
    let app = serde_json::json!({ "id": crate::core::config::site_app_id(name) }).to_string();
    if launch(&app).is_ok() {
        return Ok(());
    }
    open(&url)
}

#[cfg(not(feature = "webos"))]
pub fn open_site(_name: &str, url: &str) -> Result<(), String> {
    open(url)
}

#[cfg(feature = "webos")]
pub fn open(url: &str) -> Result<(), String> {
    let url = local_url(url).map_err(str::to_owned)?;
    let payload = serde_json::json!({
        "id": "com.webos.app.browser",
        "params": { "target": url }
    })
    .to_string();
    launch(&payload).map_err(|last| format!("The TV did not open its browser: {last}"))
}

/// Opens another app on the TV with launch parameters. With `fresh`, an app that is already
/// running is closed first: some apps only read launch parameters when they start.
#[cfg(feature = "webos")]
pub fn open_app(id: &str, params: &serde_json::Value, fresh: bool) -> Result<(), String> {
    use std::time::{Duration, Instant};
    if fresh && is_running(id) {
        let _ = luna("closeByAppId", &serde_json::json!({ "id": id }).to_string());
        // The app may take a moment to finish its own shutdown.
        let until = Instant::now() + Duration::from_secs(8);
        while is_running(id) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(250));
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    let payload = serde_json::json!({ "id": id, "params": params }).to_string();
    launch(&payload).map_err(|last| format!("The TV did not open the app: {last}"))
}

#[cfg(not(feature = "webos"))]
pub fn open_app(_id: &str, _params: &serde_json::Value, _fresh: bool) -> Result<(), String> {
    Err("Opening another app only works on the TV".into())
}

/// Whether the application manager lists the app as running.
#[cfg(feature = "webos")]
fn is_running(id: &str) -> bool {
    luna("running", "{}")
        .is_ok_and(|text| text.replace(' ', "").contains(&format!("\"id\":\"{id}\"")))
}

/// Asks the application manager to launch an app; returns luna's reply on failure.
#[cfg(feature = "webos")]
fn launch(payload: &str) -> Result<(), String> {
    luna("launch", payload).map(|_| ())
}

/// One call to the application manager; its reply when it succeeded, else what went wrong.
#[cfg(feature = "webos")]
fn luna(method: &str, payload: &str) -> Result<String, String> {
    use std::process::Command;
    let mut last = String::from("luna-send is not available");
    // The public bus is enough for a launch; the private one needs root (Homebrew Channel).
    for tool in ["/usr/bin/luna-send-pub", "/usr/bin/luna-send"] {
        match Command::new(tool)
            .args([
                "-n",
                "1",
                "-w",
                "5000",
                &format!("luna://com.webos.applicationManager/{method}"),
                payload,
            ])
            .output()
        {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout).into_owned();
                if text.contains("\"returnValue\":true") || text.contains("\"returnValue\": true") {
                    return Ok(text);
                }
                last = text.trim().chars().take(200).collect();
            }
            Err(error) => last = error.to_string(),
        }
    }
    Err(last)
}

#[cfg(not(feature = "webos"))]
pub fn open(url: &str) -> Result<(), String> {
    let url = local_url(url).map_err(str::to_owned)?;
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(&url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open a browser: {e}"))
}
