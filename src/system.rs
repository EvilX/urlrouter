//! The desktop's own default browser setting.

use crate::APP_ID;
use gio::prelude::*;
use gio_unix::DesktopAppInfo;

const SCHEMES: [&str; 2] = ["http", "https"];

fn handler(scheme: &str) -> Option<String> {
    gio::AppInfo::default_for_uri_scheme(scheme)?.id().map(|id| id.to_string())
}

/// `.desktop` id of the application that opens https links.
pub fn current() -> Option<String> {
    handler("https")
}

/// Whether URL Router receives both http and https links.
pub fn is_default() -> bool {
    let own = format!("{APP_ID}.desktop");
    SCHEMES.iter().all(|s| handler(s).as_deref() == Some(&own))
}

pub fn set_default(id: &str) -> Result<(), String> {
    let app = DesktopAppInfo::new(id).ok_or_else(|| format!("{id} is not installed"))?;
    for scheme in SCHEMES {
        app.set_as_default_for_type(&format!("x-scheme-handler/{scheme}")).map_err(|e| e.to_string())?;
    }
    Ok(())
}
