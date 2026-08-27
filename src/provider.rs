//! Talking to OpenAI- and Anthropic-shaped APIs over plain HTTP.

use crate::config::{Config, Provider};
use serde_json::{json, Value};
use std::time::Duration;

const ANTHROPIC_VERSION: &str = "2023-06-01";

/// The house style: short, typed-not-explained answers.
pub fn system_prompt(cfg: &Config, explain: bool) -> String {
    if let Some(custom) = &cfg.system_prompt {
        return custom.clone();
    }

    let editor =
        if cfg.flavor.eq_ignore_ascii_case("nvim") || cfg.flavor.eq_ignore_ascii_case("neovim") {
            "Neovim. Prefer Neovim-native answers where they differ from Vim."
        } else {
            "Vim."
        };

    let mut p = format!(
        "You are vim_hint, a terse reference for someone who already knows {editor}\n\
         \n\
         Reply with tagged lines and nothing else. No markdown, no code fences, no\n\
         backticks, no preamble. Every line must begin with one of these tags:\n\
         \n\
         keys:  the keystrokes or ex-command, alone -- no quotes, no trailing period\n\
         gloss: at most 10 words saying what those keys do\n\
         mode:  the mode the keys leave you in, ONLY when it is not NORMAL.\n\
                Put it directly after the keys/gloss pair it describes.\n\
         \n\
         Give the best answer first as a keys/gloss pair, then repeat keys/gloss for\n\
         up to 3 genuinely useful variants, most useful first. Lines without a tag\n\
         are discarded, so never write untagged prose.\n\
         \n\
         A complete answer looks exactly like this:\n\
         keys: <Esc>ciw\n\
         gloss: change the word under the cursor\n\
         mode: INSERT\n\
         keys: <Esc>caw\n\
         gloss: change the word and its trailing space\n\
         \n\
         Valid mode values: INSERT, VISUAL, VISUAL LINE, VISUAL BLOCK, REPLACE,\n\
         COMMAND, TERMINAL. Omit the mode line entirely when the keys end in NORMAL\n\
         mode, which is the common case.\n\
         \n\
         Mode prefix:\n\
         - Begin a keys value with <Esc> when those keys only work from normal mode,\n\
           so the answer is safe to type whatever mode the user is in.\n\
         - Never add <Esc> when the keys are meant to be pressed while already in\n\
           insert mode (<C-n>, <C-r>), when the answer is itself about leaving\n\
           insert mode, when it is a shell command, or when it is a set or vimrc\n\
           line.\n\
         \n\
         Rules:\n\
         - Standard vim notation: <Esc>, <C-w>, <leader>, :wq, dd, ciw.\n\
         - Give the shortest answer a proficient user would actually type.\n\
         - Never suggest plugins unless the question asks about them.\n\
         - No encouragement, no 'you can', no restating the question.\n\
         - If the question is not about vim, reply with a single keys/gloss pair\n\
           saying so."
    );

    if explain {
        p.push_str(
            "\n\nThe user asked for more detail: add up to 4 further lines at the end, \
             each tagged `note:`, explaining why it works.",
        );
    }
    p
}

/// A user-facing failure. `hint` carries the actionable next step.
pub struct ApiError {
    pub message: String,
    pub hint: Option<String>,
}

impl ApiError {
    fn new(message: impl Into<String>) -> ApiError {
        ApiError {
            message: message.into(),
            hint: None,
        }
    }
    fn with_hint(message: impl Into<String>, hint: impl Into<String>) -> ApiError {
        ApiError {
            message: message.into(),
            hint: Some(hint.into()),
        }
    }
}

fn agent(cfg: &Config) -> ureq::Agent {
    ureq::Agent::config_builder()
        // We want to read error bodies ourselves rather than have 4xx/5xx
        // surface as a transport error.
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(cfg.timeout_secs)))
        .user_agent(concat!("vim_hint/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Merge `VIM_HINT_EXTRA_BODY` over the request body, so users can reach
/// provider knobs (effort, reasoning, temperature) we do not model.
fn apply_extra(body: &mut Value, extra: &Option<Value>) {
    if let (Some(Value::Object(extra)), Some(obj)) = (extra.as_ref(), body.as_object_mut()) {
        for (k, v) in extra {
            obj.insert(k.clone(), v.clone());
        }
    }
}

pub fn ask(cfg: &Config, query: &str, explain: bool) -> Result<String, ApiError> {
    match cfg.provider {
        Provider::OpenAi => ask_openai(cfg, query, explain),
        Provider::Anthropic => ask_anthropic(cfg, query, explain),
    }
}

fn ask_openai(cfg: &Config, query: &str, explain: bool) -> Result<String, ApiError> {
    let url = format!("{}/chat/completions", cfg.base_url);
    let messages = json!([
        {"role": "system", "content": system_prompt(cfg, explain)},
        {"role": "user", "content": query},
    ]);

    // Newer OpenAI models require `max_completion_tokens`; older models and
    // most OpenAI-compatible servers only know `max_tokens`. Try the modern
    // spelling, fall back once if the server rejects it.
    for token_field in ["max_completion_tokens", "max_tokens"] {
        let mut body = json!({
            "model": cfg.model,
            "messages": messages,
        });
        body[token_field] = json!(cfg.max_tokens);
        apply_extra(&mut body, &cfg.extra_body);

        let (status, text) = send(
            cfg,
            &url,
            &[
                ("authorization", &format!("Bearer {}", cfg.api_key)),
                ("content-type", "application/json"),
            ],
            &body,
        )?;

        if status == 400 && token_field == "max_completion_tokens" && text.contains(token_field) {
            continue; // retry with the legacy field
        }
        if !(200..300).contains(&status) {
            return Err(http_error(cfg, status, &text));
        }

        let v: Value = parse_json(&text)?;
        let content = v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .trim();
        if content.is_empty() {
            return Err(ApiError::new("the model returned an empty answer"));
        }
        return Ok(content.to_string());
    }
    unreachable!()
}

fn ask_anthropic(cfg: &Config, query: &str, explain: bool) -> Result<String, ApiError> {
    let url = format!("{}/messages", cfg.base_url);
    let mut body = json!({
        "model": cfg.model,
        "max_tokens": cfg.max_tokens,
        "system": system_prompt(cfg, explain),
        "messages": [{"role": "user", "content": query}],
    });
    apply_extra(&mut body, &cfg.extra_body);

    let (status, text) = send(
        cfg,
        &url,
        &[
            ("x-api-key", &cfg.api_key),
            ("anthropic-version", ANTHROPIC_VERSION),
            ("content-type", "application/json"),
        ],
        &body,
    )?;

    if !(200..300).contains(&status) {
        return Err(http_error(cfg, status, &text));
    }

    let v: Value = parse_json(&text)?;

    if v["stop_reason"].as_str() == Some("refusal") {
        return Err(ApiError::new("the model declined to answer that one"));
    }

    let content = v["content"]
        .as_array()
        .and_then(|blocks| {
            blocks
                .iter()
                .find(|b| b["type"] == "text")
                .and_then(|b| b["text"].as_str())
        })
        .unwrap_or("")
        .trim();

    if content.is_empty() {
        return Err(ApiError::new("the model returned an empty answer"));
    }
    Ok(content.to_string())
}

fn send(
    cfg: &Config,
    url: &str,
    headers: &[(&str, &str)],
    body: &Value,
) -> Result<(u16, String), ApiError> {
    let mut req = agent(cfg).post(url);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }

    let mut resp = req
        .send(body.to_string())
        .map_err(|e| transport_error(cfg, e))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| ApiError::new(format!("could not read the response: {e}")))?;
    Ok((status, text))
}

fn parse_json(text: &str) -> Result<Value, ApiError> {
    serde_json::from_str(text).map_err(|_| {
        ApiError::new(format!(
            "unexpected response from the API: {}",
            truncate(text, 200)
        ))
    })
}

fn transport_error(cfg: &Config, e: ureq::Error) -> ApiError {
    match e {
        ureq::Error::Timeout(_) => ApiError::with_hint(
            format!("timed out after {}s", cfg.timeout_secs),
            "raise it with VIM_HINT_TIMEOUT=60",
        ),
        ureq::Error::HostNotFound => ApiError::with_hint(
            format!("could not resolve the host for {}", cfg.base_url),
            "check your connection, or VIM_HINT_BASE_URL if you set it",
        ),
        other => ApiError::with_hint(
            format!("could not reach {}: {other}", cfg.base_url),
            "check your connection, or VIM_HINT_BASE_URL if you set it",
        ),
    }
}

/// Turn a provider error body into something a human can act on.
fn http_error(cfg: &Config, status: u16, body: &str) -> ApiError {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v["error"]["message"]
                .as_str()
                .or_else(|| v["message"].as_str())
                .or_else(|| v["error"].as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| truncate(body, 200));

    match status {
        401 | 403 => ApiError::with_hint(
            format!("{} rejected the key: {detail}", cfg.provider),
            format!("the key came from ${}", cfg.key_source),
        ),
        404 => ApiError::with_hint(
            format!("model '{}' not found: {detail}", cfg.model),
            "pick another with --model or VIM_HINT_MODEL",
        ),
        429 => ApiError::with_hint(format!("rate limited: {detail}"), "wait a moment and retry"),
        500..=599 => ApiError::new(format!(
            "{} is having trouble ({status}): {detail}",
            cfg.provider
        )),
        _ => ApiError::new(format!("request failed ({status}): {detail}")),
    }
}

fn truncate(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let cut: String = s.chars().take(n).collect();
    format!("{cut}…")
}
