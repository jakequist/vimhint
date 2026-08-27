//! Hand-rolled argument parsing, so `vim_hint how do i quit` works without quotes.

use crate::config::Provider;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub query: String,
    pub provider: Option<Provider>,
    pub model: Option<String>,
    pub explain: bool,
    pub keys_only: bool,
    pub no_cache: bool,
    pub clear_cache: bool,
    pub no_color: bool,
    pub copy: bool,
    pub debug: bool,
    pub help: bool,
    pub version: bool,
}

pub fn parse<I: IntoIterator<Item = String>>(argv: I) -> Result<Args, String> {
    let mut a = Args::default();
    let mut words: Vec<String> = Vec::new();
    let mut it = argv.into_iter().peekable();
    let mut literal = false;

    while let Some(arg) = it.next() {
        if literal {
            words.push(arg);
            continue;
        }
        match arg.as_str() {
            "--" => literal = true,
            "-h" | "--help" => a.help = true,
            "-V" | "--version" => a.version = true,
            "-e" | "--explain" => a.explain = true,
            "-k" | "--keys" => a.keys_only = true,
            "-c" | "--copy" => a.copy = true,
            "--no-cache" => a.no_cache = true,
            "--clear-cache" => a.clear_cache = true,
            "--no-color" => a.no_color = true,
            "--debug" => a.debug = true,
            "-m" | "--model" => {
                a.model = Some(it.next().ok_or("--model needs a value")?);
            }
            "-p" | "--provider" => {
                let v = it.next().ok_or("--provider needs a value")?;
                a.provider = Some(
                    Provider::parse(&v)
                        .ok_or(format!("unknown provider '{v}' (openai|anthropic)"))?,
                );
            }
            other => {
                // A lone dash-prefixed token that we do not know is a typo,
                // not part of the question.
                if other.starts_with('-') && other.len() > 1 && words.is_empty() {
                    return Err(format!("unknown flag '{other}' (try --help)"));
                }
                words.push(other.to_string());
            }
        }
    }

    a.query = words.join(" ").trim().to_string();
    Ok(a)
}

pub fn help() -> String {
    format!(
        "\x1b[1mvim_hint\x1b[0m {VERSION} — ask a quick vim question, get the keystrokes back

\x1b[1mUSAGE\x1b[0m
  vim_hint <question>
  vim_hint \"how do I clear the buffer\"
  echo \"how to split vertically\" | vim_hint
  vim_hint modes        the mode map, offline — no key, no network

\x1b[1mOPTIONS\x1b[0m
  -e, --explain        add a few lines of why it works
  -k, --keys           print only the keystrokes (good for scripts)
  -c, --copy           copy the keystrokes to the clipboard
  -m, --model <name>   override the model
  -p, --provider <p>   openai | anthropic
      --no-cache       skip the local answer cache
      --clear-cache    delete every cached answer
      --no-color       plain output
      --debug          show provider, model and timing on stderr
  -h, --help           this
  -V, --version        version

\x1b[1mKEYS\x1b[0m
  The first of these that is set wins, and picks the provider with it:
    VIM_HINT_OPENAI_API_KEY
    VIM_HINT_ANTHROPIC_API_KEY
    OPENAI_API_KEY
    ANTHROPIC_API_KEY

\x1b[1mCONFIG\x1b[0m
  VIM_HINT_PROVIDER     force openai or anthropic
  VIM_HINT_MODEL        default: luna (openai) / claude-sonnet-5 (anthropic)
  VIM_HINT_BASE_URL     point at any OpenAI-compatible server
  VIM_HINT_FLAVOR       vim (default) or nvim
  VIM_HINT_MAX_TOKENS   default 500
  VIM_HINT_TIMEOUT      seconds, default 30
  VIM_HINT_EXTRA_BODY   JSON merged into the request body
  VIM_HINT_SYSTEM_PROMPT, VIM_HINT_CACHE_DIR, VIM_HINT_CACHE_TTL,
  VIM_HINT_NO_SPINNER, VIM_HINT_NO_COLOR, NO_COLOR

  https://github.com/jakequist/vim_hint"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(s: &str) -> Args {
        parse(s.split_whitespace().map(String::from)).unwrap()
    }

    #[test]
    fn bare_words_become_the_question() {
        let a = parse_str("how do i quit");
        assert_eq!(a.query, "how do i quit");
    }

    #[test]
    fn flags_are_stripped_from_the_question() {
        let a = parse_str("-e how do i quit");
        assert!(a.explain);
        assert_eq!(a.query, "how do i quit");
    }

    #[test]
    fn model_and_provider_take_values() {
        let a = parse_str("-m gpt-4o -p anthropic top of file");
        assert_eq!(a.model.as_deref(), Some("gpt-4o"));
        assert_eq!(a.provider, Some(Provider::Anthropic));
        assert_eq!(a.query, "top of file");
    }

    #[test]
    fn double_dash_ends_flag_parsing() {
        let a = parse_str("-- --explain what does this do");
        assert!(!a.explain);
        assert_eq!(a.query, "--explain what does this do");
    }

    #[test]
    fn unknown_leading_flag_is_an_error() {
        assert!(parse(["--nope".to_string()]).is_err());
    }

    #[test]
    fn missing_flag_value_is_an_error() {
        assert!(parse(["--model".to_string()]).is_err());
    }

    #[test]
    fn unknown_provider_is_an_error() {
        assert!(parse(["-p".to_string(), "cohere".to_string()]).is_err());
    }
}
