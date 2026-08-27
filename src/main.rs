mod cache;
mod cli;
mod config;
mod modes;
mod provider;
mod spinner;
mod ui;

use std::io::{IsTerminal, Read, Write};
use std::process::{Command, Stdio};
use std::time::Instant;

fn main() {
    // Rust ignores SIGPIPE, which turns `vim_hint ... | head` into a panic on
    // a broken pipe. Restore the Unix default so we exit quietly instead.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    std::process::exit(run());
}

fn run() -> i32 {
    let args = match cli::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("vim_hint: {e}");
            return 2;
        }
    };

    let style = ui::Style::detect(args.no_color);

    if args.help {
        println!("{}", strip_if_plain(&cli::help(), &style));
        return 0;
    }
    if args.version {
        println!("vim_hint {}", cli::VERSION);
        return 0;
    }
    if args.clear_cache {
        let n = cache::clear();
        println!("cleared {n} cached answer{}", if n == 1 { "" } else { "s" });
        if args.query.is_empty() {
            return 0;
        }
    }

    // A question can also arrive on stdin: `echo "..." | vim_hint`
    let query = if args.query.is_empty() && !std::io::stdin().is_terminal() {
        let mut buf = String::new();
        let _ = std::io::stdin().read_to_string(&mut buf);
        buf.trim().to_string()
    } else {
        args.query.clone()
    };

    if query.is_empty() {
        eprintln!("{}", strip_if_plain(&cli::help(), &style));
        return 2;
    }

    // The mode map is local: it works with no key, no network, no spinner.
    if query.eq_ignore_ascii_case("modes") {
        print!("{}", modes::render(&style));
        let _ = std::io::stdout().flush();
        return 0;
    }

    let cfg = match config::resolve(args.provider, args.model.clone()) {
        Ok(c) => c,
        Err(e) => return fail(&style, &e, None),
    };

    if args.debug {
        eprintln!(
            "{}",
            style.dim(&format!(
                "provider={} model={} key=${} base={}",
                cfg.provider, cfg.model, cfg.key_source, cfg.base_url
            ))
        );
    }

    let cache_key = cache::key(&[
        &cfg.provider.to_string(),
        &cfg.model,
        &cfg.flavor,
        if args.explain { "explain" } else { "brief" },
        &query,
    ]);

    let started = Instant::now();
    let mut cached = false;

    let answer = match (args.no_cache, cache::get(&cache_key)) {
        (false, Some(hit)) => {
            cached = true;
            hit
        }
        _ => {
            let label = format!("{} · {}", cfg.model, ellipsize(&query, 48));
            let mut spin = spinner::Spinner::start(label, true);
            let result = provider::ask(&cfg, &query, args.explain);
            spin.stop();

            match result {
                Ok(text) => {
                    if !args.no_cache {
                        cache::put(&cache_key, &text);
                    }
                    text
                }
                Err(e) => return fail(&style, &e.message, e.hint.as_deref()),
            }
        }
    };

    if args.debug {
        eprintln!(
            "{}",
            style.dim(&format!(
                "{} in {:.2}s",
                if cached { "cache hit" } else { "fetched" },
                started.elapsed().as_secs_f32()
            ))
        );
    }

    let hint = ui::parse(&answer);

    if args.copy {
        copy_to_clipboard(&hint.keys, &style);
    }

    if args.keys_only {
        println!("{}", hint.keys);
    } else if std::io::stdout().is_terminal() {
        // On a terminal we always lay the answer out ourselves, whether or not
        // colour is on.
        print!("{}", ui::render(&hint, &style));
        let _ = std::io::stdout().flush();
    } else {
        // Piped: emit the answer plainly so grep and friends behave.
        println!("{}", answer.trim());
    }

    0
}

/// Keep the spinner on one line; a wrapped line breaks the redraw.
fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

fn fail(style: &ui::Style, message: &str, hint: Option<&str>) -> i32 {
    eprintln!("{} {}", style.err("vim_hint:"), message);
    if let Some(h) = hint {
        eprintln!("  {}", style.gloss(h));
    }
    1
}

/// Drop ANSI codes from the help text when colour is off.
fn strip_if_plain(s: &str, style: &ui::Style) -> String {
    if style.color {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for c in chars.by_ref() {
                if c == 'm' {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn copy_to_clipboard(text: &str, style: &ui::Style) {
    let candidates: [(&str, &[&str]); 4] = [
        ("pbcopy", &[]),
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];

    for (bin, bin_args) in candidates {
        let Ok(mut child) = Command::new(bin)
            .args(bin_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
        eprintln!("{}", style.gloss(&format!("copied: {text}")));
        return;
    }
    eprintln!(
        "{}",
        style.gloss("no clipboard tool found (pbcopy, wl-copy, xclip, xsel)")
    );
}
