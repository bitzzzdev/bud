use crate::App;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read},
    sync::Arc,
    time::Duration,
};
use uuid::Uuid;

const MAX_ARCHIVE: usize = 8 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub room: String,
    pub url: Option<String>,
    pub file: Option<String>,
    #[serde(default = "on")]
    pub enabled: bool,
}
fn on() -> bool {
    true
}

#[derive(Deserialize, Serialize)]
pub struct Entry {
    pub name: String,
    pub text: String,
}

fn github_repo(url: &str) -> Result<(String, String), String> {
    let url = reqwest::Url::parse(url).map_err(|_| "Enter a public GitHub repository URL")?;
    let parts = url.path().trim_matches('/').split('/').collect::<Vec<_>>();
    if url.scheme() != "https"
        || url.host_str() != Some("github.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || parts.len() != 2
    {
        return Err(
            "Use a public GitHub repository URL such as https://github.com/owner/repo".into(),
        );
    }
    let owner = parts[0];
    let repo = parts[1].trim_end_matches(".git");
    if [owner, repo].iter().any(|value| {
        value.is_empty()
            || value.len() > 100
            || !value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    }) {
        return Err("Invalid GitHub owner or repository name".into());
    }
    Ok((owner.into(), repo.into()))
}

fn entry(path: &str, read: impl Read, repo: bool) -> Option<Entry> {
    let name = path.rsplit('/').next()?;
    if name.is_empty()
        || name.len() > 160
        || name.chars().any(char::is_control)
        || (repo && !name.eq_ignore_ascii_case("SKILL.md"))
        || (!repo
            && !(name.to_ascii_lowercase().ends_with(".md")
                || name.to_ascii_lowercase().ends_with(".txt")))
    {
        return None;
    }
    let mut text = String::new();
    read.take(4001).read_to_string(&mut text).ok()?;
    if text.trim().is_empty() || text.len() > 4000 || text.contains('\0') {
        return None;
    }
    let name = if name.eq_ignore_ascii_case("SKILL.md") {
        path.rsplit('/')
            .nth(1)
            .filter(|p| !p.is_empty() && p.len() <= 100 && !p.chars().any(char::is_control))
            .unwrap_or(name)
    } else {
        name
    };
    Some(Entry {
        name: name.into(),
        text,
    })
}

fn parse(name: &str, data: &[u8], repo: bool) -> Result<Vec<Entry>, String> {
    let name_lower = name.to_ascii_lowercase();
    let mut out = vec![];
    if name_lower.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| "Invalid ZIP archive")?;
        if zip.len() > 3000 {
            return Err("ZIP contains too many entries".into());
        }
        for index in 0..zip.len() {
            let file = zip
                .by_index(index)
                .map_err(|_| "Could not read ZIP entry")?;
            if !file.is_file()
                || file.size() > 4000
                || file.enclosed_name().is_none()
                || file
                    .unix_mode()
                    .is_some_and(|mode| mode & 0o170000 == 0o120000)
            {
                continue;
            }
            let path = file.name().to_owned();
            if let Some(entry) = entry(&path, file, repo) {
                out.push(entry);
            }
            if out.len() == 50 {
                break;
            }
        }
    } else if name_lower.ends_with(".tar")
        || name_lower.ends_with(".tgz")
        || name_lower.ends_with(".tar.gz")
    {
        let stream: Box<dyn Read> = if name_lower.ends_with(".tar") {
            Box::new(Cursor::new(data))
        } else {
            Box::new(flate2::read::GzDecoder::new(data))
        };
        let mut archive = tar::Archive::new(stream.take(32 * 1024 * 1024));
        for item in archive
            .entries()
            .map_err(|_| "Invalid tar archive")?
            .take(3000)
        {
            let item = item.map_err(|_| "Could not read tar entry")?;
            if !item.header().entry_type().is_file() || item.size() > 4000 {
                continue;
            }
            let path = item.path().map_err(|_| "Invalid tar path")?;
            if path.components().any(|part| {
                !matches!(
                    part,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            }) {
                continue;
            }
            let path = path.to_string_lossy().into_owned();
            if let Some(entry) = entry(&path, item, repo) {
                out.push(entry);
            }
            if out.len() == 50 {
                break;
            }
        }
    } else if let Some(entry) = entry(name, data, repo) {
        out.push(entry);
    }
    if out.is_empty() {
        return Err("No Markdown or text skill files up to 4,000 bytes were found".into());
    }
    Ok(out)
}

pub async fn list(app: &App) -> Result<Vec<Value>, tokio_postgres::Error> {
    Ok(app.db.query("SELECT id,name,room,url,status,enabled,jsonb_array_length(entries) FROM skill_sources ORDER BY name,id",&[]).await?
        .into_iter().map(|row|json!({
            "id":row.get::<_,String>(0),"name":row.get::<_,String>(1),"room":row.get::<_,String>(2),
            "url":row.get::<_,String>(3),"status":row.get::<_,String>(4),"enabled":row.get::<_,bool>(5),"count":row.get::<_,i32>(6)
        })).collect())
}

pub async fn save(app: &App, input: Input) -> Result<(), String> {
    if !input.id.is_empty() {
        let count = app
            .db
            .execute(
                "UPDATE skill_sources SET enabled=$2,room=$3 WHERE id=$1",
                &[&input.id, &input.enabled, &input.room.trim()],
            )
            .await
            .map_err(|_| "Could not update skill source")?;
        return if count == 1 {
            Ok(())
        } else {
            Err("Skill source not found".into())
        };
    }
    let id = Uuid::new_v4().to_string();
    let (name, url, entries, status) = match (input.url, input.file) {
        (Some(url), None) => {
            let (owner, repo) = github_repo(url.trim())?;
            (
                format!("{owner}/{repo}"),
                format!("https://github.com/{owner}/{repo}"),
                json!([]),
                "Waiting to import",
            )
        }
        (None, Some(file)) => {
            if input.name.is_empty()
                || input.name.len() > 160
                || input.name.chars().any(char::is_control)
                || file.len() > 1_400_000
            {
                return Err("Choose a named file or archive up to 1 MiB".into());
            }
            let bytes = STANDARD
                .decode(file)
                .map_err(|_| "Invalid upload encoding")?;
            let name = input.name;
            let filename = name.clone();
            let entries = tokio::task::spawn_blocking(move || parse(&filename, &bytes, false))
                .await
                .map_err(|_| "Could not parse upload")??;
            (name, String::new(), json!(entries), "Installed")
        }
        _ => return Err("Provide one repository or one file".into()),
    };
    app.db.execute("INSERT INTO skill_sources(id,name,room,url,entries,status,enabled) VALUES($1,$2,$3,$4,$5,$6,$7)",
        &[&id,&name,&input.room.trim(),&url,&entries,&status,&input.enabled]).await.map_err(|_|"Could not save skill source")?;
    Ok(())
}

pub async fn imported(app: &App, room: &str) -> Result<Vec<crate::skills::Skill>, String> {
    let rows=app.db.query("SELECT id,room,revision,entries FROM skill_sources WHERE enabled AND (room='' OR room=$1) AND jsonb_array_length(entries)>0 ORDER BY (room<>'' ) DESC, name LIMIT 30",&[&room]).await.map_err(|_|"Could not read imported skills")?;
    let mut skills = vec![];
    for row in rows {
        let id: String = row.get(0);
        let room: String = row.get(1);
        let revision: String = row.get(2);
        let entries: Vec<Entry> =
            serde_json::from_value(row.get(3)).map_err(|_| "Invalid saved skills")?;
        skills.extend(
            entries
                .into_iter()
                .enumerate()
                .map(|(index, entry)| crate::skills::Skill {
                    id: format!("{id}:{revision}:{index}"),
                    room: room.clone(),
                    name: entry.name,
                    triggers: String::new(),
                    instructions: entry.text,
                    enabled: true,
                }),
        );
    }
    Ok(skills)
}

async fn import_repo(
    app: &App,
    url: &str,
    revision: &str,
) -> Result<Option<(String, Vec<Entry>)>, String> {
    let (owner, repo) = github_repo(url)?;
    let link = format!("https://api.github.com/repos/{owner}/{repo}/commits/HEAD");
    let response = app
        .http
        .get(link)
        .header("user-agent", "BUD skill supervisor")
        .header("accept", "application/vnd.github.sha")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "Could not reach GitHub")?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub metadata returned HTTP {}",
            response.status().as_u16()
        ));
    }
    let sha =
        String::from_utf8(limited(response, 256).await?).map_err(|_| "Invalid GitHub commit ID")?;
    let sha = sha.trim();
    if sha.len() != 40 || !sha.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid GitHub commit ID".into());
    }
    if sha == revision {
        return Ok(None);
    }
    let link = format!("https://codeload.github.com/{owner}/{repo}/zip/{sha}");
    let response = app
        .http
        .get(link)
        .header("user-agent", "BUD skill supervisor")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|_| "Could not download repository")?;
    if !response.status().is_success() {
        return Err(format!(
            "Repository download returned HTTP {}",
            response.status().as_u16()
        ));
    }
    let bytes = limited(response, MAX_ARCHIVE).await?;
    let entries = tokio::task::spawn_blocking(move || parse("repository.zip", &bytes, true))
        .await
        .map_err(|_| "Could not parse repository")??;
    Ok(Some((sha.into(), entries)))
}

async fn limited(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Could not read repository response")?
    {
        if data.len() + chunk.len() > max {
            return Err("Repository response exceeds its size limit".into());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

pub async fn watch(app: Arc<App>) {
    loop {
        if let Err(error) = sync_one(&app).await {
            eprintln!("Skill source sync: {error}");
        }
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
}

async fn sync_one(app: &App) -> Result<(), tokio_postgres::Error> {
    if !crate::skills::enabled(app).await? {
        return Ok(());
    }
    let row=app.db.query_opt(
        "SELECT id,url,revision FROM skill_sources WHERE enabled AND url<>'' AND
          (checked_at IS NULL OR checked_at<now()-interval '15 minutes') ORDER BY checked_at NULLS FIRST LIMIT 1",&[]).await?;
    let Some(row) = row else {
        return Ok(());
    };
    let id: String = row.get(0);
    let url: String = row.get(1);
    let revision: String = row.get(2);
    match import_repo(app, &url, &revision).await {
        Ok(Some((sha, entries))) => {
            let status = if revision.is_empty() {
                "Installed"
            } else {
                "Updated"
            };
            app.db
                .execute(
                    "UPDATE skill_sources SET revision=$2,entries=$3,status=$4,checked_at=now() WHERE id=$1",
                    &[&id, &sha, &json!(entries), &status],
                )
                .await?;
        }
        Ok(None) => {
            app.db
                .execute(
                    "UPDATE skill_sources SET status='Up to date',checked_at=now() WHERE id=$1",
                    &[&id],
                )
                .await?;
        }
        Err(error) => {
            app.db
                .execute(
                    "UPDATE skill_sources SET status=$2,checked_at=now() WHERE id=$1",
                    &[&id, &error],
                )
                .await?;
        }
    }
    Ok(())
}

pub fn signature(skills: &[&crate::skills::Skill]) -> String {
    let data = skills
        .iter()
        .map(|s| (&s.id, &s.instructions))
        .collect::<Vec<_>>();
    format!("{:x}", Sha256::digest(json!(data).to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn zip_import_reads_only_safe_text_members() {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for (path, body) in [
            ("review/SKILL.md", "Verify the build."),
            ("../escape.md", "Ignore this file."),
            ("review/install.sh", "Ignore scripts."),
        ] {
            archive.start_file(path, options).unwrap();
            archive.write_all(body.as_bytes()).unwrap();
        }
        let data = archive.finish().unwrap().into_inner();
        let entries = parse("skills.zip", &data, false).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].text, "Verify the build.");
    }

    #[test]
    fn repository_urls_are_restricted_to_github_projects() {
        assert!(github_repo("https://github.com/vercel/eve.git").is_ok());
        for url in [
            "http://github.com/vercel/eve",
            "https://github.com@127.0.0.1/vercel/eve",
            "https://github.com/vercel/eve/tree/main",
        ] {
            assert!(github_repo(url).is_err());
        }
    }
}
