//! Optional AI advisor: sends the current energy snapshot and the user's
//! question to any OpenAI-compatible `/chat/completions` endpoint (LM Studio,
//! Ollama, llama.cpp server, or a hosted API). The answer is advisory text
//! only; it never triggers commands.

use serde_json::{Value, json};
use solar_core::config::AiConfig;
use solar_core::model::Device;
use solar_core::store::EnergyOverview;
use std::time::Duration;

pub struct AiClient {
    config: AiConfig,
    client: reqwest::Client,
}

impl AiClient {
    pub fn new(config: AiConfig) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(config.timeout_secs.clamp(5, 300)))
            .build()
            .unwrap_or_default();
        Self { config, client }
    }

    /// Build a compact, human-readable snapshot of the current state.
    pub fn build_context(
        overview: &EnergyOverview,
        devices: &[Device],
        include_devices: bool,
    ) -> String {
        let mut context = String::new();
        context.push_str("Current energy telemetry (value, unit, freshness):\n");
        if overview.values.is_empty() {
            context.push_str("- no readings available yet\n");
        }
        for (name, reading) in &overview.values {
            context.push_str(&format!(
                "- {}: {} {} ({}, {})\n",
                name,
                reading.value,
                reading.unit,
                if reading.stale { "STALE" } else { "fresh" },
                reading.source
            ));
        }
        if include_devices {
            context.push_str("\nDevices:\n");
            for device in devices {
                context.push_str(&format!(
                    "- {} [{}] {} ({})\n",
                    device.name,
                    device.id,
                    device.kind.as_str(),
                    if device.online { "online" } else { "offline" }
                ));
            }
        }
        context
    }

    /// List models available on the configured OpenAI-compatible endpoint.
    /// Supports the OpenAI `{"data":[{"id":...}]}` shape and Ollama's
    /// `{"models":[{"name":...}]}` shape.
    pub async fn list_models(&self) -> Result<Vec<String>, String> {
        if self.config.base_url.trim().is_empty() {
            return Err("[ai] base_url is empty".into());
        }
        let url = format!("{}/models", self.config.base_url.trim_end_matches('/'));
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| e.to_string())?;
        let mut request = client.get(&url);
        if !self.config.api_key.trim().is_empty() {
            request = request.bearer_auth(self.config.api_key.trim());
        }
        let response = request
            .send()
            .await
            .map_err(|e| format!("cannot reach {url}: {e}"))?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!(
                "models endpoint returned HTTP {status}: {}",
                text.chars().take(200).collect::<String>()
            ));
        }
        let value: Value =
            serde_json::from_str(&text).map_err(|e| format!("invalid JSON from {url}: {e}"))?;
        let mut models = Vec::new();
        if let Some(data) = value.get("data").and_then(Value::as_array) {
            for item in data {
                if let Some(id) = item.get("id").and_then(Value::as_str)
                    && !id.trim().is_empty()
                {
                    models.push(id.trim().to_string());
                }
            }
        } else if let Some(data) = value.get("models").and_then(Value::as_array) {
            for item in data {
                let id = item
                    .get("name")
                    .and_then(Value::as_str)
                    .or_else(|| item.get("model").and_then(Value::as_str));
                if let Some(id) = id
                    && !id.trim().is_empty()
                {
                    models.push(id.trim().to_string());
                }
            }
        }
        models.sort();
        models.dedup();
        Ok(models)
    }

    /// Ask the configured model. Returns the assistant text.
    pub async fn ask(&self, context: &str, question: &str) -> anyhow::Result<String> {
        let prompt = format!("{context}\nQuestion: {question}");
        self.complete(json!([
            {"role": "system", "content": self.config.system_prompt},
            {"role": "user", "content": prompt}
        ]))
        .await
    }

    /// Multi-turn chat with an explicit message list (system + user/assistant).
    pub async fn chat(&self, messages: Vec<Value>) -> anyhow::Result<String> {
        self.complete(Value::Array(messages)).await
    }

    async fn complete(&self, messages: Value) -> anyhow::Result<String> {
        if !self.config.enabled {
            anyhow::bail!(
                "AI advisor is disabled (set [ai] enabled = true or run `solarhub setup`)"
            );
        }
        if self.config.base_url.trim().is_empty() {
            anyhow::bail!("[ai] base_url is empty");
        }
        let url = format!(
            "{}/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );
        let mut body = json!({
            "model": self.config.model,
            "messages": messages,
            "temperature": 0.2,
            "max_tokens": self.config.max_tokens,
            "stream": false
        });
        if !self.config.reasoning_effort.trim().is_empty() {
            body["reasoning_effort"] = json!(self.config.reasoning_effort.trim());
        }
        let mut request = self.client.post(&url).json(&body);
        if !self.config.api_key.trim().is_empty() {
            request = request.bearer_auth(self.config.api_key.trim());
        }
        let response = request
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("cannot reach AI endpoint {url}: {e}"))?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            anyhow::bail!(
                "AI endpoint returned HTTP {status}: {}",
                text.chars().take(300).collect::<String>()
            );
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| anyhow::anyhow!("AI endpoint returned invalid JSON: {e}"))?;
        extract_content(&value)
            .ok_or_else(|| anyhow::anyhow!("AI response has no choices[0].message.content"))
    }
}

/// Parse OpenAI-style responses, including Ollama's native `/api/chat` shape.
pub fn extract_content(value: &Value) -> Option<String> {
    if let Some(message) = value
        .get("choices")
        .and_then(|choices| choices.get(0))
        .and_then(|choice| choice.get("message"))
    {
        if let Some(content) = message.get("content").and_then(Value::as_str)
            && !content.trim().is_empty()
        {
            return Some(content.trim().to_string());
        }
        // Reasoning models (e.g. Gemma reasoning variants in LM Studio) can
        // leave `content` empty and put the text into `reasoning_content`.
        if let Some(reasoning) = message.get("reasoning_content").and_then(Value::as_str)
            && !reasoning.trim().is_empty()
        {
            return Some(reasoning.trim().to_string());
        }
    }
    if let Some(content) = value
        .get("message")
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
    {
        return Some(content.trim().to_string());
    }
    value
        .get("response")
        .and_then(Value::as_str)
        .map(|text| text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_openai_and_ollama_shapes() {
        let openai = json!({"choices": [{"message": {"content": " hello "}}]});
        assert_eq!(extract_content(&openai).as_deref(), Some("hello"));
        let ollama = json!({"message": {"content": "hi"}});
        assert_eq!(extract_content(&ollama).as_deref(), Some("hi"));
        let legacy = json!({"response": "ok"});
        assert_eq!(extract_content(&legacy).as_deref(), Some("ok"));
        let reasoning =
            json!({"choices": [{"message": {"content": "", "reasoning_content": "thinking"}}]});
        assert_eq!(extract_content(&reasoning).as_deref(), Some("thinking"));
        assert_eq!(extract_content(&json!({})), None);
    }
}
