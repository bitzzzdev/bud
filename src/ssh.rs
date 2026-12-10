use serde::{Deserialize, Serialize};
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    time::timeout,
};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub hosts: Vec<Host>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub id: String,
    hostname: String,
    port: u16,
    username: String,
    identity_file: PathBuf,
    known_hosts: PathBuf,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default)]
    pub restartable: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Uptime,
    Disk,
    ServiceStatus { service: String },
    RestartService { service: String },
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'@'))
}

impl Config {
    pub fn validate(&self) -> Result<(), &'static str> {
        let mut seen = std::collections::HashSet::new();
        for host in &self.hosts {
            if !identifier(&host.id)
                || !seen.insert(&host.id)
                || !identifier(&host.username)
                || host.username.contains('@')
                || host.hostname.is_empty()
                || host.hostname.starts_with('-')
                || !host
                    .hostname
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
                || host.port == 0
                || !host.identity_file.is_absolute()
                || !host.known_hosts.is_absolute()
                || !host
                    .services
                    .iter()
                    .all(|s| identifier(s) && s.ends_with(".service"))
                || !host.restartable.iter().all(|s| host.services.contains(s))
            {
                return Err("Invalid SSH host configuration");
            }
            #[cfg(unix)]
            if let Ok(metadata) = std::fs::metadata(&host.identity_file) {
                use std::os::unix::fs::PermissionsExt;
                if metadata.permissions().mode() & 0o077 != 0 {
                    return Err("SSH private key permissions must restrict access to its owner");
                }
            }
        }
        Ok(())
    }
}

impl Host {
    pub fn command(&self, action: &Action) -> Option<String> {
        Some(match action {
            Action::Uptime => "/usr/bin/uptime".into(),
            Action::Disk => "/usr/bin/df -hP".into(),
            Action::ServiceStatus { service } if self.services.contains(service) => format!(
                "/usr/bin/systemctl show --property=Id,ActiveState,SubState,Result -- {service}"
            ),
            Action::RestartService { service } if self.restartable.contains(service) => {
                format!("/usr/bin/sudo -n /usr/bin/systemctl restart -- {service}")
            }
            _ => return None,
        })
    }

    pub async fn execute(&self, command: &str) -> Result<String, &'static str> {
        let known_hosts = self
            .known_hosts
            .to_str()
            .ok_or("Invalid known_hosts path")?;
        // OpenSSH expands tokens and parses quoting in UserKnownHostsFile.
        if known_hosts.contains(['"', '\\', '%', '$', '\n', '\r']) {
            return Err("Unsupported characters in known_hosts path");
        }
        let mut child = Command::new("ssh")
            .args([
                "-F",
                "/dev/null",
                "-n",
                "-T",
                "-o",
                "BatchMode=yes",
                "-o",
                "IdentitiesOnly=yes",
                "-o",
                "IdentityAgent=none",
                "-o",
                "StrictHostKeyChecking=yes",
                "-o",
                "GlobalKnownHostsFile=/dev/null",
                "-o",
                "ForwardAgent=no",
                "-o",
                "ClearAllForwardings=yes",
                "-o",
                "ConnectTimeout=8",
            ])
            .arg("-o")
            .arg(format!("UserKnownHostsFile=\"{known_hosts}\""))
            .arg("-p")
            .arg(self.port.to_string())
            .arg("-i")
            .arg(&self.identity_file)
            .arg("-l")
            .arg(&self.username)
            .arg("--")
            .arg(&self.hostname)
            .arg(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_remove("SSH_AUTH_SOCK")
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| "Could not start OpenSSH")?;
        let stdout = child.stdout.take().ok_or("Missing SSH stdout")?;
        let stderr = child.stderr.take().ok_or("Missing SSH stderr")?;
        let (out, err, status) = timeout(Duration::from_secs(25), async {
            tokio::join!(bounded_output(stdout), bounded_output(stderr), child.wait())
        })
        .await
        .map_err(|_| "SSH timed out. Check the service state before retrying.")?;
        let status = status.map_err(|_| "Could not read SSH exit status")?;
        Ok(format!(
            "Exit status: {}\n{}{}",
            status
                .code()
                .map_or_else(|| "unknown".into(), |n| n.to_string()),
            out.map_err(|_| "Could not read SSH output")?,
            if status.success() {
                String::new()
            } else {
                let _ = err;
                "\nSSH or the remote command failed. Check host trust, key access and service permissions.".into()
            }
        ))
    }
}

async fn bounded_output(mut stream: impl AsyncRead + Unpin) -> std::io::Result<String> {
    let mut retained = Vec::new();
    let mut buffer = [0; 4096];
    let mut truncated = false;
    loop {
        let n = stream.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        let keep = n.min(8192usize.saturating_sub(retained.len()));
        retained.extend_from_slice(&buffer[..keep]);
        truncated |= keep < n;
    }
    let mut output = String::from_utf8_lossy(&retained).into_owned();
    if truncated {
        output.push_str("\n[Output truncated]");
    }
    Ok(output)
}
