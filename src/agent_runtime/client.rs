use crate::App;
use serde_json::Value;

pub fn password() -> Result<String, std::env::VarError> {
    std::env::var("BUD_AGENT_PASSWORD").or_else(|_| std::env::var("BUD_OPENCODE_PASSWORD"))
}

pub(super) async fn request(
    app: &App,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> Result<reqwest::Response, String> {
    let config = app
        .config
        .agent_runtime
        .as_ref()
        .ok_or("BUD Agent backend is not configured")?;
    let password = password().map_err(|_| "Set BUD_AGENT_PASSWORD for the BUD Agent backend")?;
    if password.len() < 16 {
        return Err("BUD_AGENT_PASSWORD must be at least 16 bytes".into());
    }
    let request = app
        .http
        .request(
            method,
            format!("{}{path}", config.url.trim_end_matches('/')),
        )
        .basic_auth("opencode", Some(password));
    let request = if path.ends_with("/wait") {
        request.timeout(std::time::Duration::from_secs(86400))
    } else {
        request
    };
    let request = if let Some(body) = body {
        request.json(&body)
    } else {
        request
    };
    let response = request
        .send()
        .await
        .map_err(|_| "Could not reach the local BUD Agent backend")?;
    if !response.status().is_success() {
        return Err(format!(
            "BUD Agent returned HTTP {} for {}",
            response.status().as_u16(),
            path.split('?').next().unwrap_or("request")
        ));
    }
    Ok(response)
}

pub(super) async fn read(mut response: reqwest::Response) -> Result<Value, String> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Could not read BUD Agent response")?
    {
        if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err("BUD Agent response exceeded 8 MiB".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "Invalid BUD Agent response".into())
}

pub async fn ready(app: &App) -> Result<(), String> {
    let data = read(request(app, reqwest::Method::GET, "/api/info", None).await?).await?;
    let tag = include_str!("../../agent.lock")
        .lines()
        .next()
        .ok_or("Missing BUD Agent pin")?;
    let version = tag.trim_start_matches('v');
    if data["version"] != version {
        return Err(format!("BUD requires BUD Agent {version}"));
    }
    Ok(())
}
