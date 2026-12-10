use crate::config::Provider;
use reqwest::{Client, Method};
use serde_json::{Value, json};

pub async fn send(
    client: &Client,
    provider: &Provider,
    operation: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let method = if body.is_some() {
        Method::POST
    } else {
        Method::GET
    };
    let mut request = client.request(method, provider.endpoint(operation)?);
    let key = provider.api_key.clone().or_else(|| {
        provider
            .key_env
            .as_ref()
            .and_then(|name| std::env::var(name).ok())
    });
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    if let Some(body) = body {
        request = request.json(&body);
    }
    let mut response = request
        .send()
        .await
        .map_err(|_| "Provider request failed")?;
    if !response.status().is_success() {
        return Err(format!(
            "Provider returned HTTP {}",
            response.status().as_u16()
        ));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Provider response could not be read")?
    {
        if chunk.len() > (12 * 1024 * 1024usize).saturating_sub(bytes.len()) {
            return Err("Provider response exceeded size limit".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "Provider returned invalid JSON".into())
}

pub async fn models(client: &Client, provider: &Provider) -> Result<Value, String> {
    let source = send(client, provider, "models", None).await?;
    let models: Vec<_> = source["data"]
        .as_array()
        .ok_or("Provider has no model catalog")?
        .iter()
        .filter_map(|m| {
            let id = m["id"].as_str()?;
            let zero = |name: &str| {
                let price = &m["pricing"][name];
                price.as_f64().or_else(|| price.as_str()?.parse().ok()) == Some(0.0)
            };
            Some(json!({
                "id":id, "name":m["name"].as_str().unwrap_or(id),
                "free":id.ends_with(":free") || (zero("prompt") && zero("completion")),
                "tools":m["supported_parameters"].as_array().map(|a| a.iter().any(|p|p=="tools"))
            }))
        })
        .collect();
    Ok(json!({"models":models}))
}

pub async fn completion(
    client: &Client,
    provider: &Provider,
    body: Value,
) -> Result<Value, String> {
    let response = send(client, provider, "chat/completions", Some(body)).await?;
    let message = response["choices"][0]["message"].clone();
    if !message.is_object() {
        return Err("Provider returned no assistant message".into());
    }
    Ok(message)
}
