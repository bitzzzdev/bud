use crate::App;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub async fn list(app: &App, project: &str, prefix: &str) -> Result<Value, String> {
    if prefix.len() > 1024 || prefix.chars().any(char::is_control) {
        return Err("Enter a valid file path".into());
    }
    let workspace = super::selected_project(app, project)?;
    let (folder, filter) = prefix.rsplit_once('/').unwrap_or(("", prefix));
    let directory = if prefix.starts_with("~/") {
        let root = &app
            .config
            .agent_runtime
            .as_ref()
            .ok_or("BUD Agent is unavailable")?
            .project_root;
        root.join(folder.strip_prefix("~/").unwrap_or(""))
    } else if prefix.starts_with('/') {
        PathBuf::from(if folder.is_empty() { "/" } else { folder })
    } else {
        workspace.join(folder)
    };
    let directory = allowed_directory(app, &workspace, &directory)?;
    let mut entries = tokio::fs::read_dir(directory)
        .await
        .map_err(|_| "Cannot list this folder")?;
    let mut matches = Vec::new();
    let filter = filter.to_lowercase();
    for _ in 0..2000 {
        let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|_| "Cannot list this folder")?
        else {
            break;
        };
        let Some(name) = entry.file_name().into_string().ok() else {
            continue;
        };
        if name.starts_with('.')
            || name.chars().any(char::is_control)
            || !name.to_lowercase().starts_with(&filter)
        {
            continue;
        }
        let Ok(kind) = entry.file_type().await else {
            continue;
        };
        if kind.is_file() || kind.is_dir() {
            matches.push((!kind.is_dir(), name, entry.path()));
        }
    }
    matches.sort_unstable();
    Ok(
        json!({"files": matches.into_iter().take(25).map(|(file, name, path)| {
        json!({"name": name, "path":path, "directory":!file})
    }).collect::<Vec<_>>()}),
    )
}

fn allowed_directory(app: &App, workspace: &Path, candidate: &Path) -> Result<PathBuf, String> {
    let candidate = candidate.to_str().ok_or("Invalid file path")?;
    let path = app
        .config
        .project(candidate)?
        .ok_or("Choose a project folder")?;
    if path.starts_with(workspace) {
        return Ok(path);
    }
    let shared = app
        .config
        .agent_runtime
        .as_ref()
        .ok_or("BUD Agent is unavailable")?;
    if shared
        .project_root
        .canonicalize()
        .is_ok_and(|root| path.starts_with(root))
    {
        return Ok(path);
    }
    Err("Choose a file inside the selected workspace or configured shared project root".into())
}

fn starts_word(text: &str, offset: usize) -> bool {
    text[..offset]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace)
}

fn quoted_tags<'a>(text: &'a str, trigger: &'static str) -> impl Iterator<Item = String> + 'a {
    text.match_indices(trigger).filter_map(|(offset, _)| {
        if !starts_word(text, offset) {
            return None;
        }
        let rest = &text[offset + 1..];
        let mut parser = serde_json::Deserializer::from_str(rest).into_iter::<String>();
        let path = parser.next()?.ok()?;
        rest[parser.byte_offset()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
            .then_some(path)
    })
}

pub async fn files(app: &App, workspace: &Path, text: &str) -> Result<Vec<Value>, String> {
    let mut paths = std::collections::BTreeSet::new();
    for tag in quoted_tags(text, "@\"") {
        let path = Path::new(&tag);
        if !path.is_absolute() || tag.chars().any(char::is_control) {
            return Err("Attach a file using its absolute VPS path".into());
        }
        let canonical = path
            .canonicalize()
            .map_err(|_| "An attached file is unavailable")?;
        let parent = canonical.parent().ok_or("Invalid file attachment")?;
        if allowed_directory(app, workspace, parent)? != parent {
            return Err("An attached file changed location".into());
        }
        let info = tokio::fs::metadata(&canonical)
            .await
            .map_err(|_| "An attached file is unavailable")?;
        if !info.is_file() || info.len() > 20 * 1024 * 1024 {
            return Err("Attach regular files up to 20 MB each".into());
        }
        paths.insert(canonical);
        if paths.len() > 32 {
            return Err("Attach up to 32 files per prompt".into());
        }
    }
    paths.iter().map(PathBuf::as_path).map(attachment).collect()
}

fn attachment(path: &Path) -> Result<Value, String> {
    let uri = reqwest::Url::from_file_path(path).map_err(|_| "Invalid file attachment")?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid file name")?;
    Ok(json!({"uri":uri.as_str(),"name":name}))
}

pub async fn skill_ids(app: &App, project: &str, text: &str) -> Result<Vec<String>, String> {
    let mentions: Vec<_> = text
        .split_whitespace()
        .filter_map(|word| word.strip_prefix('$'))
        .filter(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        })
        .map(str::to_owned)
        .chain(quoted_tags(text, "$\""))
        .take(32)
        .collect();
    if mentions.is_empty() {
        return Ok(Vec::new());
    }
    let catalog = super::skills(app, project).await?;
    Ok(catalog["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let id = item["id"].as_str()?;
            let name = item["name"].as_str().unwrap_or(id);
            (mentions
                .iter()
                .any(|mention| mention == name || mention == id))
            .then(|| id.to_owned())
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{attachment, quoted_tags};
    use std::path::Path;

    #[test]
    fn recognizes_only_standalone_quoted_file_tags() {
        let text = r#"Compare @"/srv/project one/README.md" and @"/srv/project-two/a\"b.md" email@"ignored" @"/ignored"suffix"#;
        assert_eq!(
            quoted_tags(text, "@\"").collect::<Vec<_>>(),
            ["/srv/project one/README.md", "/srv/project-two/a\"b.md"]
        );
    }

    #[test]
    fn sends_a_string_name_and_encoded_uri() {
        let file = attachment(Path::new("/srv/sibling/notes #1.txt")).unwrap();
        assert_eq!(file["name"], "notes #1.txt");
        assert_eq!(file["uri"], "file:///srv/sibling/notes%20%231.txt");
    }
}
