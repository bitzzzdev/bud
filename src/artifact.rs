use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use tokio::io::AsyncWriteExt;

#[derive(Deserialize, Serialize)]
pub struct Artifact {
    pub url: String,
    pub sha256: String,
}

impl Artifact {
    pub fn validate(&self) -> Result<reqwest::Url, &'static str> {
        let url = reqwest::Url::parse(&self.url).map_err(|_| "Invalid artifact URL")?;
        if !allowed(&url)
            || url.host_str() != Some("github.com")
            || !url.path().contains("/releases/download/")
            || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || self.sha256.len() != 64
        {
            return Err("Enter a GitHub Releases download URL and a 64-character SHA-256");
        }
        Ok(url)
    }

    pub async fn stage(&self, client: &reqwest::Client, workspace: &Path) -> Result<(), String> {
        let mut url = self.validate()?;
        let mut response = client
            .get(url.clone())
            .send()
            .await
            .map_err(|_| "Artifact download failed")?;
        for _ in 0..4 {
            if !response.status().is_redirection() {
                break;
            }
            let next = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| url.join(v).ok())
                .filter(allowed)
                .ok_or("Artifact redirect is not allowed")?;
            url = next;
            response = client
                .get(url.clone())
                .send()
                .await
                .map_err(|_| "Artifact download failed")?;
        }
        if !response.status().is_success() {
            return Err(format!(
                "Artifact download returned HTTP {}",
                response.status().as_u16()
            ));
        }
        let file = workspace.join("artifact.download");
        // A previous download may have been cancelled before verification.
        match tokio::fs::remove_file(&file).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Cannot clean up the incomplete artifact".into()),
        }
        let mut output = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
            .await
            .map_err(|_| "Cannot create artifact file")?;
        let mut digest = Sha256::new();
        let mut bytes = 0;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "Artifact download interrupted")?
        {
            bytes += chunk.len();
            if bytes > 128 * 1024 * 1024 {
                return Err("Artifact exceeds 128 MiB".into());
            }
            digest.update(&chunk);
            output
                .write_all(&chunk)
                .await
                .map_err(|_| "Cannot write artifact file")?;
        }
        if !format!("{:x}", digest.finalize()).eq_ignore_ascii_case(&self.sha256) {
            return Err("Artifact checksum mismatch. File was not made executable.".into());
        }
        drop(output);
        let executable = workspace.join("artifact");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700))
                .await
                .map_err(|_| "Cannot mark artifact executable")?;
        }
        tokio::fs::rename(file, executable)
            .await
            .map_err(|_| "Cannot stage verified artifact".to_owned())
    }
}

fn allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}
