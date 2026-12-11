use crate::App;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;

pub const VERSION: &str = "2.5.1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub url: String,
    pub project_root: PathBuf,
}

impl Config {
    pub fn validate(&self) -> Result<(), &'static str> {
        let url = reqwest::Url::parse(&self.url).map_err(|_| "Invalid OpenCode URL")?;
        if url.scheme() != "http"
            || url.host_str() != Some("127.0.0.1")
            || url.port().is_none()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || !self.project_root.is_absolute()
        {
            return Err("OpenCode requires a 127.0.0.1 HTTP origin and an absolute project_root");
        }
        Ok(())
    }
}

pub fn project(app: &App, path: &str) -> Result<Option<PathBuf>, String> {
    let Some(config) = &app.config.opencode else {
        return Ok(None);
    };
    let Some(path) = app.config.approved_project(path)? else {
        return Ok(None);
    };
    let root = config
        .project_root
        .canonicalize()
        .map_err(|_| "OpenCode project root is unavailable")?;
    Ok(path.starts_with(root).then_some(path))
}

async fn request(
    app: &App,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> Result<reqwest::Response, String> {
    let config = app
        .config
        .opencode
        .as_ref()
        .ok_or("OpenCode backend is not configured")?;
    let password = std::env::var("BUD_OPENCODE_PASSWORD")
        .map_err(|_| "Set BUD_OPENCODE_PASSWORD for the OpenCode backend")?;
    if password.len() < 16 {
        return Err("BUD_OPENCODE_PASSWORD must be at least 16 bytes".into());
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
        .map_err(|_| "Could not reach the local OpenCode backend")?;
    if !response.status().is_success() {
        return Err(format!(
            "OpenCode returned HTTP {} for {}",
            response.status().as_u16(),
            path.split('?').next().unwrap_or("request")
        ));
    }
    Ok(response)
}

async fn read(mut response: reqwest::Response) -> Result<Value, String> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Could not read OpenCode response")?
    {
        if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err("OpenCode response exceeded 8 MiB".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "Invalid OpenCode response".into())
}

pub async fn ready(app: &App) -> Result<(), String> {
    let data = read(request(app, reqwest::Method::GET, "/api/info", None).await?).await?;
    if data["version"] != VERSION {
        return Err(format!("BUD requires OpenCode {VERSION}"));
    }
    Ok(())
}

pub async fn session(app: &App, id: &str) -> Result<Option<String>, String> {
    app.db
        .query_opt("SELECT opencode_session FROM runs WHERE id=$1", &[&id])
        .await
        .map(|row| row.and_then(|row| row.get(0)))
        .map_err(|_| "Could not read OpenCode session link".into())
}

pub async fn stop(app: &App, id: &str) -> Result<(), String> {
    if let Some(session) = session(app, id).await? {
        request(
            app,
            reqwest::Method::POST,
            &format!("/api/session/{session}/interrupt"),
            None,
        )
        .await?;
    }
    Ok(())
}

pub async fn permissions(app: &App, id: &str) -> Result<Value, String> {
    let session = session(app, id)
        .await?
        .ok_or("Run has no OpenCode session")?;
    let response = read(
        request(
            app,
            reqwest::Method::GET,
            &format!("/api/session/{session}/permission"),
            None,
        )
        .await?,
    )
    .await?;
    let data = response["data"]
        .as_array()
        .ok_or("OpenCode did not return permission requests")?;
    Ok(
        json!({"data":data.iter().map(|entry|json!({"id":entry["id"],"action":entry["action"],"resources":entry["resources"]})).collect::<Vec<_>>()}),
    )
}

pub async fn reply(app: &App, id: &str, permission: &str, decision: &str) -> Result<(), String> {
    if !["once", "always", "reject"].contains(&decision)
        || permission.len() > 100
        || !permission
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || permission.is_empty()
    {
        return Err("Invalid permission request or decision".into());
    }
    let session = session(app, id)
        .await?
        .ok_or("Run has no OpenCode session")?;
    request(
        app,
        reqwest::Method::POST,
        &format!("/api/session/{session}/permission/{permission}/reply"),
        Some(json!({"decision":decision})),
    )
    .await?;
    Ok(())
}

pub async fn run(
    app: &App,
    id: &str,
    path: &str,
    provider: &str,
    model: &str,
    prompt: &str,
) -> Result<String, String> {
    let directory =
        project(app, path)?.ok_or("Select a project inside the configured OpenCode root")?;
    let existing = session(app, id).await?;
    let session = if let Some(session) = existing {
        session
    } else {
        let title: String = prompt.chars().take(80).collect();
        let variant: String = app
            .db
            .query_one("SELECT effort FROM runs WHERE id=$1", &[&id])
            .await
            .map_err(|_| "Could not read run model effort")?
            .get(0);
        let mut selected = json!({"providerID": provider, "id": model});
        if !variant.is_empty() {
            selected["variant"] = json!(variant);
        }
        let result = read(
            request(
                app,
                reqwest::Method::POST,
                "/api/session",
                Some(json!({
                    "title":title,"location":{"directory":directory},"model":selected
                })),
            )
            .await?,
        )
        .await?;
        let session = result["data"]["id"]
            .as_str()
            .filter(|s| {
                s.starts_with("ses_") && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            })
            .ok_or("OpenCode did not return a valid session ID")?;
        app.db
            .execute(
                "UPDATE runs SET opencode_session=$2 WHERE id=$1",
                &[&id, &session],
            )
            .await
            .map_err(|_| "Could not save OpenCode session link")?;
        session.to_owned()
    };
    let note = app
        .db
        .query_opt(
            "SELECT id,body FROM events WHERE run_id=$1 AND kind='owner' ORDER BY id DESC LIMIT 1",
            &[&id],
        )
        .await
        .map_err(|_| "Could not load follow-up")?;
    let (sequence, text) = note
        .map(|row| (row.get::<_, i64>(0), row.get::<_, String>(1)))
        .unwrap_or((0, prompt.to_owned()));
    let durable_id = format!("msg_{}_{sequence}", id.replace('-', ""));
    let path = format!("/api/session/{session}");
    let still_working: bool = app
        .db
        .query_one("SELECT status='working' FROM runs WHERE id=$1", &[&id])
        .await
        .map_err(|_| "Could not read run state")?
        .get(0);
    if !still_working {
        return Err("Run is no longer active".into());
    }
    request(
        app,
        reqwest::Method::POST,
        &format!("{path}/prompt"),
        Some(json!({"id":durable_id,"text":text})),
    )
    .await?;
    let _ = crate::db::event(&app.db, id, "phase", "OpenCode is running the session.").await;
    let _ = crate::db::event(&app.db, id, "response_start", "").await;
    let wait_path = format!("/api/experimental/session/{session}/wait");
    let wait = request(app, reqwest::Method::POST, &wait_path, None);
    tokio::pin!(wait);
    let mut projection = Projection::default();
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
    loop {
        tokio::select! {
            result = &mut wait => { result?; break; }
            _ = tick.tick() => {
                let rows = messages(app, &path).await?;
                if let Some(turn) = current_turn(&rows, &durable_id) {
                    projection.record(app, id, turn).await?;
                }
            }
        }
    }
    let rows = messages(app, &path).await?;
    let turn = current_turn(&rows, &durable_id).ok_or("OpenCode has not delivered this prompt")?;
    projection.record(app, id, turn).await?;
    for message in turn {
        if message["type"] != "assistant" {
            continue;
        }
        if message["error"].is_object() {
            return Err(
                "OpenCode reported a model execution error. Inspect its session for details."
                    .into(),
            );
        }
        if let Some(parts) = message["content"].as_array() {
            let reply = parts
                .iter()
                .filter(|part| part["type"] == "text")
                .filter_map(|part| part["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            if !reply.trim().is_empty() {
                return Ok(reply.chars().filter(|&c| c != '\0').take(24000).collect());
            }
        }
    }
    Err("OpenCode finished without a visible assistant reply".into())
}

#[derive(Default)]
struct Projection {
    tools: std::collections::HashSet<String>,
    visible: std::collections::HashMap<String, usize>,
}

impl Projection {
    async fn record(&mut self, app: &App, id: &str, turn: &[Value]) -> Result<(), String> {
        for message in turn
            .iter()
            .rev()
            .filter(|message| message["type"] == "assistant")
        {
            let Some(content) = message["content"].as_array() else {
                continue;
            };
            for (index, part) in content.iter().enumerate() {
                let key = format!("{}:{index}", message["id"]);
                if part["type"] == "text"
                    && let Some(text) = part["text"].as_str()
                {
                    let position = self.visible.entry(key).or_default();
                    if let Some(delta) = text.get(*position..)
                        && !delta.is_empty()
                    {
                        let safe: String =
                            delta.chars().filter(|&c| c != '\0').take(24000).collect();
                        crate::db::event(&app.db, id, "response_delta", &safe)
                            .await
                            .map_err(|_| "Could not save streamed OpenCode response")?;
                        *position = text.len();
                    }
                } else if part["type"] == "tool" && self.tools.insert(key) {
                    let label: String = part["name"]
                        .as_str()
                        .unwrap_or("OpenCode tool")
                        .chars()
                        .filter(|&c| c != '\0')
                        .take(250)
                        .collect();
                    crate::db::event(&app.db, id, "tool", &label)
                        .await
                        .map_err(|_| "Could not save OpenCode tool call")?;
                }
            }
        }
        Ok(())
    }
}

async fn messages(app: &App, path: &str) -> Result<Vec<Value>, String> {
    let response = read(
        request(
            app,
            reqwest::Method::GET,
            &format!("{path}/message?limit=100&order=desc"),
            None,
        )
        .await?,
    )
    .await?;
    response["data"]
        .as_array()
        .cloned()
        .ok_or("OpenCode did not return session messages".into())
}

fn current_turn<'a>(rows: &'a [Value], prompt: &str) -> Option<&'a [Value]> {
    rows.iter()
        .position(|message| message["id"] == prompt)
        .map(|index| &rows[..index])
}
