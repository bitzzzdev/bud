use serde::Deserialize;
use std::{collections::HashSet, path::PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub origin: String,
    pub bind: String,
    pub owner_email: String,
    pub workspace_root: PathBuf,
    pub project_root: Option<PathBuf>,
    pub providers: Vec<Provider>,
    pub openai_worker: Option<ApiWorker>,
    pub codex: Option<Codex>,
    pub terminal_shell: Option<PathBuf>,
    pub native: Option<Native>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub base: String,
    pub key_env: Option<String>,
    #[serde(skip)]
    pub api_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApiWorker {
    pub provider: String,
    pub model: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Codex {
    pub binary: PathBuf,
    pub bubblewrap: PathBuf,
    pub codex_home: PathBuf,
    pub path: String,
    #[serde(default)]
    pub desktop: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Native {
    pub bubblewrap: PathBuf,
    #[serde(default)]
    pub checks: std::collections::BTreeMap<String, Vec<String>>,
}

impl Config {
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        let file = std::env::var("DESK_CONFIG").unwrap_or_else(|_| "desk.toml".into());
        let config: Self = toml::from_str(&std::fs::read_to_string(file)?)?;
        let origin = reqwest::Url::parse(&config.origin)?;
        let local = config.local();
        if origin.origin().ascii_serialization() != config.origin
            || !(origin.scheme() == "https" || local)
            || !config
                .bind
                .parse::<std::net::SocketAddr>()?
                .ip()
                .is_loopback()
            || !config.workspace_root.is_absolute()
            || config
                .project_root
                .as_ref()
                .is_some_and(|p| !p.is_absolute())
            || config.owner_email.trim().is_empty()
            || config
                .terminal_shell
                .as_ref()
                .is_some_and(|p| !p.is_absolute())
            || config.providers.is_empty()
        {
            return Err("Invalid origin, loopback bind, workspace root, owner or providers".into());
        }
        let mut ids = HashSet::new();
        for provider in &config.providers {
            if provider.id.is_empty() || !ids.insert(&provider.id) {
                return Err("Provider IDs must be nonempty and unique".into());
            }
            provider.endpoint("models")?;
        }
        if let Some(worker) = &config.openai_worker
            && (config.provider(&worker.provider).is_none() || worker.model.trim().is_empty())
        {
            return Err("OpenAI worker requires a configured provider and model".into());
        }
        if let Some(codex) = &config.codex
            && ![&codex.binary, &codex.bubblewrap, &codex.codex_home]
                .iter()
                .all(|p| p.is_absolute())
        {
            return Err("Codex paths must be absolute".into());
        }
        if let Some(native) = &config.native
            && (!native.bubblewrap.is_absolute()
                || native.checks.iter().any(|(name, args)| {
                    name.is_empty()
                        || name.len() > 80
                        || args.is_empty()
                        || !args[0].starts_with("/usr/")
                }))
        {
            return Err(
                "Native checks need a name and an absolute executable path under /usr".into(),
            );
        }
        Ok(config)
    }

    pub fn project(&self, selection: &str) -> Result<Option<PathBuf>, &'static str> {
        use std::path::{Component, Path};
        if selection.is_empty() {
            return Ok(None);
        }
        if selection.len() > 512
            || Path::new(selection)
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err("Enter a project directory relative to the approved project root");
        }
        let root = self
            .project_root
            .as_ref()
            .ok_or("VPS project access is disabled")?
            .canonicalize()
            .map_err(|_| "Project root unavailable")?;
        let directory = root
            .join(selection)
            .canonicalize()
            .map_err(|_| "Project directory unavailable")?;
        if directory == root || !directory.starts_with(&root) || !directory.is_dir() {
            return Err("Project must be a directory under the approved root");
        }
        Ok(Some(directory))
    }

    pub fn local(&self) -> bool {
        self.origin.starts_with("http://127.0.0.1:")
    }

    pub fn provider(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|p| p.id == id)
    }
}

impl Provider {
    pub fn endpoint(&self, suffix: &str) -> Result<reqwest::Url, &'static str> {
        let mut url = reqwest::Url::parse(&self.base).map_err(|_| "Invalid provider URL")?;
        let loopback = matches!(url.host_str(), Some("127.0.0.1" | "[::1]"));
        if !(url.scheme() == "https" || (url.scheme() == "http" && loopback))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || url.query().is_some()
        {
            return Err("Provider URL must use HTTPS or loopback HTTP");
        }
        url.set_path(&format!("{}/{}", url.path().trim_end_matches('/'), suffix));
        Ok(url)
    }
}
