mod agents;
mod artifact;
mod checkpoint;
mod command_review;
mod config;
mod db;
mod native;
mod provider;
mod settings;
mod skill_sources;
mod skills;
mod terminal;
mod web;
mod worker;

use config::Config;
use std::{sync::Arc, time::Duration};

struct App {
    config: Config,
    db: tokio_postgres::Client,
    http: reqwest::Client,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let role = std::env::args().nth(1).unwrap_or_else(|| "web".into());
    if role == "hash-password" {
        return web::hash_password();
    }
    let config = Config::load()?;
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(100))
        .build()?;
    let app = Arc::new(App {
        config,
        db: db::connect().await?,
        http,
    });
    match role.as_str() {
        "web" => web::serve(app).await,
        "worker" => tokio::select! {
            result = worker::serve(app) => result,
            result = shutdown() => result.map_err(Into::into),
        },
        _ => Err("Expected web, worker, or hash-password".into()),
    }
}

#[cfg(unix)]
async fn shutdown() -> std::io::Result<()> {
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result,
        _ = terminate.recv() => Ok(()),
    }
}

#[cfg(not(unix))]
async fn shutdown() -> std::io::Result<()> {
    tokio::signal::ctrl_c().await
}
