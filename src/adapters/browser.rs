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

/// Opens another app on the TV with launch parameters.
#[cfg(feature = "webos")]
pub fn open_app(id: &str, params: &serde_json::Value) -> Result<(), String> {
    let payload = serde_json::json!({ "id": id, "params": params }).to_string();
    launch(&payload).map_err(|last| format!("The TV did not open the app: {last}"))
}

#[cfg(not(feature = "webos"))]
pub fn open_app(_id: &str, _params: &serde_json::Value) -> Result<(), String> {
    Err("Opening another app only works on the TV".into())
}

/// Asks the application manager to launch an app; returns luna's reply on failure.
#[cfg(feature = "webos")]
fn launch(payload: &str) -> Result<(), String> {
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
                "luna://com.webos.applicationManager/launch",
                payload,
            ])
            .output()
        {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout);
                if text.contains("\"returnValue\":true") || text.contains("\"returnValue\": true") {
                    return Ok(());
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
