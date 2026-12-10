use crate::App;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Default, Deserialize, Serialize)]
pub struct State {
    pub history: Vec<Value>,
    pub step: usize,
    pub changed: bool,
    #[serde(default)]
    pub inspected: bool,
    pub verified: bool,
    pub stalls: u8,
    pub recent_actions: Vec<String>,
    pub activity: String,
    #[serde(default)]
    pub resume_note: String,
    #[serde(default)]
    pub last_followup: i64,
    pub skills: String,
    pub advice: String,
    #[serde(default)]
    pub library: String,
}

pub async fn load(app: &App, id: &str) -> Result<State, String> {
    app.db
        .query_opt(
            "SELECT state FROM native_checkpoints WHERE run_id=$1",
            &[&id],
        )
        .await
        .map_err(|_| "Could not load coding checkpoint")?
        .map(|row| serde_json::from_value(row.get(0)).map_err(|_| "Invalid coding checkpoint"))
        .unwrap_or_else(|| Ok(State::default()))
        .map_err(Into::into)
}

pub async fn save(app: &App, id: &str, state: &State, pending: bool) -> Result<(), String> {
    let n = app
        .db
        .execute(
            "INSERT INTO native_checkpoints (run_id,state,pending)
         SELECT id,$2,$3 FROM runs WHERE id=$1 AND (status='working' OR
           (status='interrupting' AND NOT $3 AND EXISTS (SELECT 1 FROM native_checkpoints WHERE run_id=$1 AND pending))) FOR UPDATE
         ON CONFLICT(run_id) DO UPDATE SET state=EXCLUDED.state,pending=EXCLUDED.pending",
            &[&id, &json!(state), &pending],
        )
        .await
        .map_err(|_| "Could not save coding checkpoint")?;
    if n == 0 {
        return Err("Run no longer active".into());
    }
    Ok(())
}
