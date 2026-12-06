//! OS clipboard access that does not go through the webview clipboard API.
//! On macOS, `navigator.clipboard.readText` / a write after an `await` either
//! shows a native Paste button or is rejected once the click gesture ends.

use arboard::Clipboard;

pub fn read_text() -> Result<String, String> {
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.get_text().map_err(|e| e.to_string())
}

pub fn write_text(text: String) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.set_text(text).map_err(|e| e.to_string())
}
