//! Sends a recording to Jifly and gets back the editor link that opens it (POST /v1/captures).

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

/// Set JIFLY_API_URL when building to use another API (e.g. a local one).
const API_URL: &str = match option_env!("JIFLY_API_URL") {
    Some(url) => url,
    None => "https://api.jifly.app",
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptureResponse {
    editor_url: String,
}

#[derive(Deserialize)]
struct ErrorBody {
    detail: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    message: String,
}

/// Only links to the Jifly editor are opened, whatever the server answers.
fn editor_link(url: &str) -> Option<&str> {
    let ok = url.starts_with("https://jifly.app/editor?")
        || (cfg!(debug_assertions) && url.starts_with("http://jifly.localhost:5173/editor?"));
    ok.then_some(url)
}

pub fn send(path: &Path) -> Result<String, String> {
    let body = std::fs::read(path).map_err(|_| "The recording couldn't be read.".to_string())?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent(concat!("JiflyCapture/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .post(format!("{API_URL}/v1/captures"))
        .header("Content-Type", "video/mp4")
        .body(body)
        .send()
        .map_err(|_| "Can't reach Jifly. Check your connection and try again.".to_string())?;
    if !response.status().is_success() {
        eprintln!("[capture] upload answered {}", response.status());
        let message = response
            .json::<ErrorBody>()
            .map(|b| b.detail.message)
            .unwrap_or_else(|_| "Something went wrong. Please try again.".to_string());
        return Err(message);
    }
    let answer: CaptureResponse = response
        .json()
        .map_err(|_| "Jifly sent an unexpected answer.".to_string())?;
    editor_link(&answer.editor_url)
        .map(str::to_string)
        .ok_or_else(|| "Jifly sent an unexpected answer.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_opens_the_editor() {
        assert!(editor_link("https://jifly.app/editor?capture=abc").is_some());
        assert!(editor_link("https://evil.example/editor?capture=abc").is_none());
        assert!(editor_link("https://jifly.app.evil.example/editor?x").is_none());
    }
}
