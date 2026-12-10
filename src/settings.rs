use crate::{
    App,
    config::{KILO_GATEWAY_BASE, KILO_LEGACY_BASE, Provider, provider_base},
};
use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, AeadCore, OsRng, Payload},
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ProviderUpdate {
    pub base: String,
    pub api_key: Option<String>,
}

fn cipher() -> Result<Aes256Gcm, String> {
    let value = std::env::var("BUD_SETTINGS_KEY")
        .map_err(|_| "Add BUD_SETTINGS_KEY on the VPS to save API keys")?;
    let bytes = hex::decode(value.trim())
        .map_err(|_| "BUD_SETTINGS_KEY must contain 64 hexadecimal characters")?;
    Aes256Gcm::new_from_slice(&bytes)
        .map_err(|_| "BUD_SETTINGS_KEY must contain 64 hexadecimal characters".into())
}

pub async fn migrate_kilo_gateway(
    db: &tokio_postgres::Client,
) -> Result<(), tokio_postgres::Error> {
    db.execute(
        "UPDATE provider_settings SET base=$1 WHERE id='kilo' AND rtrim(base,'/')=$2",
        &[&KILO_GATEWAY_BASE, &KILO_LEGACY_BASE],
    )
    .await?;
    Ok(())
}

pub async fn resolve(app: &App, id: &str) -> Result<Provider, String> {
    let mut provider = app.config.provider(id).ok_or("Unknown provider")?.clone();
    if let Some(row) = app
        .db
        .query_opt(
            "SELECT base,encrypted_key FROM provider_settings WHERE id=$1",
            &[&id],
        )
        .await
        .map_err(|_| "Could not read provider settings")?
    {
        let stored_base: String = row.get(0);
        let base = provider_base(id, &stored_base).to_owned();
        let saved: Option<String> = row.get(1);
        if base != provider.base {
            provider.key_env = None;
        }
        provider.base = base;
        if let Some(secret) = saved {
            if secret.is_empty() {
                provider.key_env = None;
            } else {
                let bytes = hex::decode(secret).map_err(|_| "Invalid stored provider key")?;
                if bytes.len() < 12 {
                    return Err("Invalid stored provider key".into());
                }
                let (nonce, encrypted) = bytes.split_at(12);
                let data = cipher()?
                    .decrypt(
                        nonce.into(),
                        Payload {
                            msg: encrypted,
                            aad: id.as_bytes(),
                        },
                    )
                    .map_err(|_| "Could not decrypt provider key")?;
                provider.api_key =
                    Some(String::from_utf8(data).map_err(|_| "Invalid stored provider key")?);
            }
        }
    }
    Ok(provider)
}

pub async fn save(app: &App, id: &str, update: ProviderUpdate) -> Result<(), String> {
    let mut provider = app.config.provider(id).ok_or("Unknown provider")?.clone();
    provider.base = provider_base(id, update.base.trim().trim_end_matches('/')).to_owned();
    provider.endpoint("models")?;
    let encrypted = match update.api_key.as_deref().map(str::trim) {
        None => None,
        Some("") => Some(String::new()),
        Some(key) if key.len() <= 4096 && key.bytes().all(|b| b.is_ascii_graphic()) => {
            let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
            let output = cipher()?
                .encrypt(
                    &nonce,
                    Payload {
                        msg: key.as_bytes(),
                        aad: id.as_bytes(),
                    },
                )
                .map_err(|_| "Could not encrypt provider key")?;
            Some(hex::encode([nonce.as_slice(), output.as_slice()].concat()))
        }
        _ => return Err("Invalid API key".into()),
    };
    app.db.execute(
        "INSERT INTO provider_settings (id,base,encrypted_key) VALUES ($1,$2,$3)
         ON CONFLICT(id) DO UPDATE SET base=EXCLUDED.base, encrypted_key=CASE
         WHEN EXCLUDED.encrypted_key IS NOT NULL THEN EXCLUDED.encrypted_key
         WHEN provider_settings.base<>EXCLUDED.base THEN '' ELSE provider_settings.encrypted_key END",
         &[&id,&provider.base,&encrypted]
    ).await.map_err(|_| "Could not save provider settings")?;
    Ok(())
}

pub async fn worker(app: &App) -> Result<Option<(String, String)>, String> {
    let row = app
        .db
        .query_opt(
            "SELECT worker_provider,worker_model FROM preferences WHERE singleton",
            &[],
        )
        .await
        .map_err(|_| "Could not read worker settings")?;
    if let Some(row) = row {
        let id: String = row.get(0);
        let model: String = row.get(1);
        return Ok((!id.is_empty()).then_some((id, model)));
    }
    Ok(app
        .config
        .openai_worker
        .as_ref()
        .map(|worker| (worker.provider.clone(), worker.model.clone())))
}
