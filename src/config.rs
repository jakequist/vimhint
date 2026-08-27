//! Provider / key / model resolution from the environment.

use std::fmt;

pub const DEFAULT_OPENAI_MODEL: &str = "gpt-5.6-luna";
pub const DEFAULT_ANTHROPIC_MODEL: &str = "claude-sonnet-5";

const DEFAULT_OPENAI_BASE: &str = "https://api.openai.com/v1";
const DEFAULT_ANTHROPIC_BASE: &str = "https://api.anthropic.com/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    OpenAi,
    Anthropic,
}

impl Provider {
    pub fn parse(s: &str) -> Option<Provider> {
        match s.trim().to_ascii_lowercase().as_str() {
            "openai" | "oai" => Some(Provider::OpenAi),
            "anthropic" | "claude" => Some(Provider::Anthropic),
            _ => None,
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            Provider::OpenAi => DEFAULT_OPENAI_MODEL,
            Provider::Anthropic => DEFAULT_ANTHROPIC_MODEL,
        }
    }

    pub fn default_base_url(&self) -> &'static str {
        match self {
            Provider::OpenAi => DEFAULT_OPENAI_BASE,
            Provider::Anthropic => DEFAULT_ANTHROPIC_BASE,
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Provider::OpenAi => "openai",
            Provider::Anthropic => "anthropic",
        })
    }
}

/// Env vars consulted in order. The first one that is set and non-empty picks
/// both the provider and the key.
pub const KEY_ORDER: [(Provider, &str); 4] = [
    (Provider::OpenAi, "VIM_HINT_OPENAI_API_KEY"),
    (Provider::Anthropic, "VIM_HINT_ANTHROPIC_API_KEY"),
    (Provider::OpenAi, "OPENAI_API_KEY"),
    (Provider::Anthropic, "ANTHROPIC_API_KEY"),
];

/// Friendly short names, so `-m luna` and `-m sonnet` do what you expect.
/// Anything not listed passes through untouched.
const MODEL_ALIASES: [(&str, &str); 6] = [
    ("luna", "gpt-5.6-luna"),
    ("sonnet", "claude-sonnet-5"),
    ("opus", "claude-opus-5"),
    ("haiku", "claude-haiku-4-5"),
    ("fable", "claude-fable-5"),
    ("4o", "gpt-4o"),
];

pub fn resolve_alias(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    MODEL_ALIASES
        .iter()
        .find(|(alias, _)| *alias == lower)
        .map(|(_, full)| full.to_string())
        .unwrap_or_else(|| name.trim().to_string())
}

#[derive(Debug, Clone)]
pub struct Config {
    pub provider: Provider,
    pub api_key: String,
    pub key_source: String,
    pub model: String,
    pub base_url: String,
    pub max_tokens: u32,
    pub timeout_secs: u64,
    pub flavor: String,
    pub system_prompt: Option<String>,
    pub extra_body: Option<serde_json::Value>,
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Look up a key for one specific provider, most specific var first.
fn key_for(provider: Provider) -> Option<(String, String)> {
    let names: &[&str] = match provider {
        Provider::OpenAi => &[
            "VIM_HINT_OPENAI_API_KEY",
            "OPENAI_API_KEY",
            "VIM_HINT_API_KEY",
        ],
        Provider::Anthropic => &[
            "VIM_HINT_ANTHROPIC_API_KEY",
            "ANTHROPIC_API_KEY",
            "VIM_HINT_API_KEY",
        ],
    };
    names
        .iter()
        .find_map(|n| env_nonempty(n).map(|v| (v, n.to_string())))
}

/// Resolve everything, honouring CLI overrides where present.
pub fn resolve(
    provider_override: Option<Provider>,
    model_override: Option<String>,
) -> Result<Config, String> {
    let requested = provider_override
        .or_else(|| env_nonempty("VIM_HINT_PROVIDER").and_then(|v| Provider::parse(&v)));

    let (provider, api_key, key_source) = match requested {
        Some(p) => {
            let (k, src) = key_for(p).ok_or_else(|| missing_key_for(p))?;
            (p, k, src)
        }
        None => KEY_ORDER
            .iter()
            .find_map(|(p, name)| env_nonempty(name).map(|k| (*p, k, name.to_string())))
            .ok_or_else(no_key_at_all)?,
    };

    let model = model_override
        .or_else(|| env_nonempty("VIM_HINT_MODEL"))
        .map(|m| resolve_alias(&m))
        .unwrap_or_else(|| provider.default_model().to_string());

    let base_url = env_nonempty("VIM_HINT_BASE_URL")
        .unwrap_or_else(|| provider.default_base_url().to_string())
        .trim_end_matches('/')
        .to_string();

    let max_tokens = env_nonempty("VIM_HINT_MAX_TOKENS")
        .and_then(|v| v.parse().ok())
        .unwrap_or(500);

    let timeout_secs = env_nonempty("VIM_HINT_TIMEOUT")
        .and_then(|v| v.parse().ok())
        .unwrap_or(30);

    let flavor = env_nonempty("VIM_HINT_FLAVOR").unwrap_or_else(|| "vim".to_string());

    let extra_body = match env_nonempty("VIM_HINT_EXTRA_BODY") {
        Some(raw) => Some(
            serde_json::from_str(&raw)
                .map_err(|e| format!("VIM_HINT_EXTRA_BODY is not valid JSON: {e}"))?,
        ),
        None => None,
    };

    Ok(Config {
        provider,
        api_key,
        key_source,
        model,
        base_url,
        max_tokens,
        timeout_secs,
        flavor,
        system_prompt: env_nonempty("VIM_HINT_SYSTEM_PROMPT"),
        extra_body,
    })
}

fn missing_key_for(p: Provider) -> String {
    let vars = match p {
        Provider::OpenAi => "VIM_HINT_OPENAI_API_KEY or OPENAI_API_KEY",
        Provider::Anthropic => "VIM_HINT_ANTHROPIC_API_KEY or ANTHROPIC_API_KEY",
    };
    format!("provider '{p}' was requested but no key is set.\n  Set {vars}.")
}

fn no_key_at_all() -> String {
    let mut m = String::from("no API key found. vim_hint looks for, in order:\n");
    for (_, name) in KEY_ORDER.iter() {
        m.push_str(&format!("    {name}\n"));
    }
    m.push_str("\n  export OPENAI_API_KEY=sk-...      # or an Anthropic key");
    m
}
