mod provider;
mod ssh;

use axum::{
    Json, Router,
    extract::{Request, State},
    http::{HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use provider::{Chat, ProviderRequest};
use serde::Deserialize;
use serde_json::{Value, json};
use ssh::{Action, Config};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

type ApiError = (StatusCode, Json<Value>);
type ApiResult = Result<Json<Value>, ApiError>;

fn error(status: StatusCode, message: impl Into<String>) -> ApiError {
    (status, Json(json!({"error": message.into()})))
}

fn invalid(message: &str) -> ApiError {
    error(StatusCode::BAD_REQUEST, message)
}

struct App {
    config: Config,
    client: reqwest::Client,
    pending: Mutex<HashMap<Uuid, Pending>>,
}

struct Pending {
    host: usize,
    command: String,
    expires: Instant,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::var_os("VPS_DESK_CONFIG")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".config/vps-agent-desk/agent.toml"))
        })
        .ok_or("Set VPS_DESK_CONFIG to the agent TOML path")?;
    let config = match std::fs::read_to_string(&path) {
        Ok(source) => toml::from_str::<Config>(&source)
            .map_err(|e| format!("Invalid agent configuration: {}", e.message()))?,
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                && std::env::var_os("VPS_DESK_CONFIG").is_none() =>
        {
            Config::default()
        }
        Err(e) => return Err(e.into()),
    };
    config.validate()?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(65))
        .build()?;
    let app = Arc::new(App {
        config,
        client,
        pending: Mutex::default(),
    });
    let router = Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../ui/index.html")) }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [("content-type", "text/javascript")],
                    include_str!("../ui/app.js"),
                )
            }),
        )
        .route(
            "/app.css",
            get(|| async {
                (
                    [("content-type", "text/css")],
                    include_str!("../ui/app.css"),
                )
            }),
        )
        .route("/api/setup", get(setup))
        .route("/api/models", post(models))
        .route("/api/chat", post(chat))
        .route("/api/approve", post(approve))
        .with_state(app)
        .layer(middleware::from_fn(local_only));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3210").await?;
    println!("VPS Agent Desk is running at http://127.0.0.1:3210");
    axum::serve(listener, router).await?;
    Ok(())
}

async fn local_only(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let local_host = headers.get("host").and_then(|v| v.to_str().ok()) == Some("127.0.0.1:3210");
    let allowed_origin = headers
        .get("origin")
        .is_none_or(|v| v == "http://127.0.0.1:3210");
    let app_mutation =
        request.method() != "POST" || headers.get("x-vps-desk").is_some_and(|v| v == "1");
    if !local_host || !allowed_origin || !app_mutation {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    response.headers_mut().extend([
        (axum::http::header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        (axum::http::header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")),
        (axum::http::header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
    ]);
    response
}

async fn setup(State(app): State<Arc<App>>) -> Json<Value> {
    let hosts: Vec<_> = app
        .config
        .hosts
        .iter()
        .map(|h| {
            json!({
                "id": h.id, "services": h.services, "restartable": h.restartable
            })
        })
        .collect();
    Json(json!({"hosts":hosts, "providers":provider::PRESETS}))
}

async fn models(State(app): State<Arc<App>>, Json(request): Json<ProviderRequest>) -> ApiResult {
    Ok(Json(provider::models(&app.client, &request).await?))
}

async fn chat(State(app): State<Arc<App>>, Json(request): Json<Chat>) -> ApiResult {
    let host = match request.host.as_deref() {
        Some(id) => Some(
            app.config
                .hosts
                .iter()
                .position(|h| h.id == id)
                .ok_or(invalid("Unknown VPS profile"))?,
        ),
        None => None,
    };
    let reply = provider::chat(&app.client, &request, host.map(|i| &app.config.hosts[i])).await?;
    let Some(action): Option<Action> = reply.action else {
        return Ok(Json(json!({"text": reply.text})));
    };
    let host = host.ok_or(invalid(
        "Select a VPS profile before requesting an operation",
    ))?;
    let command = app.config.hosts[host].command(&action).ok_or(invalid(
        "Operation is outside this profile's allowed services",
    ))?;
    let id = Uuid::new_v4();
    let mut pending = app
        .pending
        .lock()
        .map_err(|_| invalid("Approval store unavailable"))?;
    let now = Instant::now();
    pending.retain(|_, entry| entry.expires > now);
    if pending.len() >= 64 {
        return Err(error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many outstanding approvals",
        ));
    }
    pending.insert(
        id,
        Pending {
            host,
            command: command.clone(),
            expires: now + Duration::from_secs(300),
        },
    );
    Ok(Json(json!({"text": reply.text, "proposal": {
        "id":id, "host":app.config.hosts[host].id, "command":command, "action":action
    }})))
}

#[derive(Deserialize)]
struct Decision {
    id: Uuid,
    run: bool,
}

async fn approve(State(app): State<Arc<App>>, Json(decision): Json<Decision>) -> ApiResult {
    let pending = app
        .pending
        .lock()
        .map_err(|_| invalid("Approval store unavailable"))?
        .remove(&decision.id)
        .filter(|entry| entry.expires > Instant::now())
        .ok_or(invalid(
            "This approval has expired or has already been used",
        ))?;
    if !decision.run {
        return Ok(Json(json!({"dismissed":true})));
    }
    let output = app.config.hosts[pending.host]
        .execute(&pending.command)
        .await
        .map_err(|e| error(StatusCode::BAD_GATEWAY, e))?;
    Ok(Json(json!({"output":output})))
}
