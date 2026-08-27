//! Terminal styling and rendering of a hint.

use std::io::IsTerminal;

/// 256-colour palette used across the UI.
const KEYS: &str = "\x1b[1;38;5;51m"; // bold bright cyan
const GLOSS: &str = "\x1b[38;5;245m"; // soft grey
const ACCENT: &str = "\x1b[38;5;213m"; // pink
const ERR: &str = "\x1b[1;38;5;203m"; // soft red
const ESC: &str = "\x1b[1;38;5;214m"; // amber, for key badges
const BRACKET: &str = "\x1b[38;5;240m"; // the <> around a description
const DIM: &str = "\x1b[2m";
const RESET: &str = "\x1b[0m";

#[derive(Clone, Copy)]
pub struct Style {
    pub color: bool,
}

impl Style {
    /// Colour is on when stdout is a TTY, unless the user opted out.
    pub fn detect(force_off: bool) -> Style {
        let opted_out = force_off
            || std::env::var_os("NO_COLOR").is_some()
            || std::env::var_os("VIM_HINT_NO_COLOR").is_some()
            || std::env::var("TERM").map(|t| t == "dumb").unwrap_or(false);
        Style {
            color: !opted_out && std::io::stdout().is_terminal(),
        }
    }

    fn paint(&self, code: &str, s: &str) -> String {
        if self.color {
            format!("{code}{s}{RESET}")
        } else {
            s.to_string()
        }
    }

    pub fn keys(&self, s: &str) -> String {
        self.paint(KEYS, s)
    }
    pub fn gloss(&self, s: &str) -> String {
        self.paint(GLOSS, s)
    }
    pub fn accent(&self, s: &str) -> String {
        self.paint(ACCENT, s)
    }
    pub fn dim(&self, s: &str) -> String {
        self.paint(DIM, s)
    }
    pub fn err(&self, s: &str) -> String {
        self.paint(ERR, s)
    }
    pub fn esc(&self, s: &str) -> String {
        self.paint(ESC, s)
    }

    /// A description, wrapped in angle brackets so it is obviously not
    /// something to type. Square brackets are keys; angle brackets are prose.
    pub fn described(&self, s: &str) -> String {
        let text = s.trim().trim_end_matches('.');
        format!(
            "{}{}{}",
            self.paint(BRACKET, "<"),
            self.gloss(text),
            self.paint(BRACKET, ">")
        )
    }

    /// Each vim mode gets its own colour, so the mode you land in is
    /// recognisable before you have read the word.
    pub fn mode(&self, name: &str) -> String {
        self.paint(mode_color(name), name)
    }
}

/// Colour for a mode name. Matches on the first word so "VISUAL LINE" and
/// "VISUAL BLOCK" share the VISUAL colour.
pub fn mode_color(name: &str) -> &'static str {
    match name
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase()
        .as_str()
    {
        "INSERT" => "\x1b[1;38;5;114m",  // green
        "VISUAL" => "\x1b[1;38;5;215m",  // orange
        "REPLACE" => "\x1b[1;38;5;203m", // red
        "COMMAND" => "\x1b[1;38;5;141m", // violet
        "TERMINAL" => "\x1b[1;38;5;80m", // teal
        _ => "\x1b[1;38;5;75m",          // NORMAL: blue
    }
}

/// A parsed answer: the headline keystrokes, an optional gloss, and variants.
#[derive(Debug, PartialEq)]
pub struct Hint {
    pub keys: String,
    pub gloss: Option<String>,
    /// The mode these keys leave you in, when it is not NORMAL.
    pub mode: Option<String>,
    pub variants: Vec<(String, String)>,
    pub notes: Vec<String>,
}

/// The model marks a mode change with a trailing `mode: INSERT` line.
fn strip_mode_prefix(line: &str) -> Option<String> {
    let rest = line.strip_prefix("mode:").or_else(|| {
        line.get(..5)
            .filter(|p| p.eq_ignore_ascii_case("mode:"))
            .and_then(|_| line.get(5..))
    })?;
    let name = rest.trim().to_ascii_uppercase();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Strip the markdown an LLM sprinkles in even when told not to.
fn clean(line: &str) -> String {
    let mut s = line.trim().to_string();
    if s.starts_with("```") {
        return String::new();
    }
    // `gg` -> gg, **gg** -> gg
    for fence in ["**", "`"] {
        while s.starts_with(fence) && s.ends_with(fence) && s.len() > 2 * fence.len() {
            s = s[fence.len()..s.len() - fence.len()].trim().to_string();
        }
    }
    s.trim_start_matches("$ ").trim().to_string()
}

/// Split a variant line such as `G — last line` into its two halves.
fn split_variant(line: &str) -> Option<(String, String)> {
    for sep in [" — ", " – ", " -- ", " - ", "\t"] {
        if let Some((k, v)) = line.split_once(sep) {
            let (k, v) = (clean(k), v.trim().to_string());
            if !k.is_empty() && !v.is_empty() {
                return Some((k, v));
            }
        }
    }
    None
}

/// Does this line read as keystrokes rather than prose? Used to recover when a
/// model puts a variant's description on its own line instead of after a dash.
fn looks_like_keys(line: &str) -> bool {
    let line = line.trim();
    if line.is_empty() {
        return false;
    }
    // Vim notation or an ex command is unambiguous.
    if key_token(line).is_some() || line.starts_with(':') {
        return true;
    }
    // A run of plain letters longer than any real command is prose:
    // `ciw`, `gg`, `yyp` are keys; `indent`, `delete` are not.
    let alpha_only = line.chars().all(|c| c.is_ascii_alphabetic());
    if alpha_only && line.chars().count() > 4 {
        return false;
    }
    line.split_whitespace().count() == 1 && line.chars().count() <= 12
}

/// Turn raw model output into a `Hint`.
///
/// The model is asked for tagged lines (`keys:` / `gloss:` / `mode:` / `note:`),
/// which is unambiguous. If a model ignores that contract entirely -- a local
/// model behind `VIM_HINT_BASE_URL`, say -- we fall back to reading the shape of
/// the lines instead, so a stubborn model still renders rather than breaking.
pub fn parse(raw: &str) -> Hint {
    parse_tagged(raw).unwrap_or_else(|| parse_loose(raw))
}

/// Match `name:` at the start of a line and return the value after it.
fn tag<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let head = line.get(..name.len())?;
    if !head.eq_ignore_ascii_case(name) {
        return None;
    }
    Some(line.get(name.len()..)?.strip_prefix(':')?.trim())
}

/// Parse the tagged contract. `keys:` opens an entry and `gloss:` fills it, so
/// repeating the pair yields the headline followed by its variants -- no
/// separator to escape, and no guessing what a line is.
fn parse_tagged(raw: &str) -> Option<Hint> {
    // (keys, gloss, mode) -- mode attaches to the entry it follows, exactly like
    // gloss. Treating it as global would let a variant's mode be reported as the
    // headline's, which is worse than saying nothing.
    let mut entries: Vec<(String, String, Option<String>)> = Vec::new();
    let mut notes = Vec::new();

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("```") {
            continue;
        }

        if let Some(v) = tag(line, "keys") {
            let keys = clean(v);
            if !keys.is_empty() {
                entries.push((keys, String::new(), None));
            }
        } else if let Some(v) = tag(line, "gloss") {
            if let Some(last) = entries.last_mut() {
                if last.1.is_empty() {
                    last.1 = clean(v);
                }
            }
        } else if let Some(v) = tag(line, "mode") {
            let m = clean(v).to_ascii_uppercase();
            if let (false, Some(last)) = (m.is_empty(), entries.last_mut()) {
                last.2 = Some(m);
            }
        } else if let Some(v) = tag(line, "note") {
            let n = clean(v);
            if !n.is_empty() {
                notes.push(n);
            }
        }
        // Untagged lines are discarded: the contract says every line is tagged.
    }

    if entries.is_empty() {
        return None;
    }

    let (keys, gloss, mode) = entries.remove(0);
    Some(Hint {
        keys,
        gloss: Some(gloss).filter(|g| !g.is_empty()),
        mode,
        variants: entries.into_iter().map(|(k, g, _)| (k, g)).collect(),
        notes,
    })
}

/// Shape-based fallback for models that ignore the tagged contract.
fn parse_loose(raw: &str) -> Hint {
    let all: Vec<String> = raw.lines().map(clean).filter(|l| !l.is_empty()).collect();

    // Lift the `mode:` marker out first so it does not disturb the
    // line-1-is-keys / line-2-is-gloss shape below.
    let mut mode = None;
    let mut lines: Vec<String> = Vec::with_capacity(all.len());
    for line in all {
        match strip_mode_prefix(&line) {
            Some(m) => mode = Some(m),
            None => lines.push(line),
        }
    }

    let mut hint = Hint {
        keys: lines.first().cloned().unwrap_or_default(),
        gloss: None,
        mode,
        variants: Vec::new(),
        notes: Vec::new(),
    };

    let mut i = 1;

    // Line 2 is the gloss, as long as it reads as prose rather than keys.
    if let Some(second) = lines.get(1) {
        if split_variant(second).is_none() && !looks_like_keys(second) {
            hint.gloss = Some(second.clone());
            i = 2;
        }
    }

    while i < lines.len() {
        let line = &lines[i];

        if let Some(pair) = split_variant(line) {
            // "keys - description" on one line, the format we ask for.
            hint.variants.push(pair);
            i += 1;
        } else if looks_like_keys(line) {
            // Some models split a variant over two lines instead. Pair them up
            // rather than dropping both into notes as raw text.
            let described = lines
                .get(i + 1)
                .filter(|next| split_variant(next).is_none() && !looks_like_keys(next));
            match described {
                Some(desc) => {
                    hint.variants.push((line.clone(), desc.clone()));
                    i += 2;
                }
                None => {
                    hint.variants.push((line.clone(), String::new()));
                    i += 1;
                }
            }
        } else {
            hint.notes.push(line.clone());
            i += 1;
        }
    }
    hint
}

/// Match a special key in vim notation at the start of `s` -- `<Esc>`, `<CR>`,
/// `<Space>`, `<Up>`, `<C-w>`, `<leader>` and friends. Returns the token body
/// and how many bytes it spans.
///
/// Deliberately strict: vim's own `<` and `>` are indent commands, so `<<` and
/// `>>` must not be mistaken for a key.
fn key_token(s: &str) -> Option<(&str, usize)> {
    let bytes = s.as_bytes();
    if bytes.first() != Some(&b'<') {
        return None;
    }
    if !bytes.get(1).is_some_and(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let close = s.find('>')?;
    let body = &s[1..close];
    if body
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        Some((body, close + 1))
    } else {
        None
    }
}

/// How a key token is displayed. Plain named keys are upper-cased for contrast;
/// modifier chords keep their exact case, because in vim `<C-w>` and `<C-W>` are
/// two different commands.
fn badge_text(body: &str) -> String {
    if body.contains('-') {
        format!("[{body}]")
    } else {
        format!("[{}]", body.to_ascii_uppercase())
    }
}

/// Render one keystroke string, badging every special key and returning the
/// *visible* width so variant columns line up regardless of colour codes.
pub fn paint_keys(keys: &str, style: &Style, headline: bool) -> (String, usize) {
    let keys = keys.trim();
    let mut out = String::new();
    let mut width = 0usize;
    let mut literal = String::new();

    let flush = |out: &mut String, width: &mut usize, literal: &mut String| {
        if literal.is_empty() {
            return;
        }
        out.push_str(&if headline {
            style.keys(literal)
        } else {
            style.accent(literal)
        });
        *width += literal.chars().count();
        literal.clear();
    };

    let mut i = 0;
    while i < keys.len() {
        if let Some((body, len)) = key_token(&keys[i..]) {
            flush(&mut out, &mut width, &mut literal);
            let badge = badge_text(body);
            width += badge.chars().count();
            out.push_str(&style.esc(&badge));
            i += len;
            // Models sometimes write "<Esc> gg"; a space straight after a key
            // is never meaningful (a real space is <Space>), so drop it.
            while keys[i..].starts_with(' ') {
                i += 1;
            }
        } else {
            let ch = keys[i..].chars().next().unwrap_or_default();
            literal.push(ch);
            i += ch.len_utf8();
        }
    }
    flush(&mut out, &mut width, &mut literal);
    (out, width)
}

/// Render a hint for a terminal: indented, coloured, with an aligned variant table.
pub fn render(hint: &Hint, style: &Style) -> String {
    let mut out = String::new();
    out.push('\n');
    let (keys, _) = paint_keys(&hint.keys, style, true);
    out.push_str(&format!("  {keys}\n"));

    if let Some(g) = &hint.gloss {
        out.push_str(&format!("  {}\n", style.described(g)));
    }

    if let Some(m) = &hint.mode {
        out.push_str(&format!(
            "  {} {} {}\n",
            style.dim("→"),
            style.dim("leaves you in"),
            style.mode(m)
        ));
    }

    // Variants mirror the headline: keys on their own line, description under
    // it. Keeping the two shapes identical is what makes the output scannable.
    if !hint.variants.is_empty() {
        out.push('\n');
        for (keys, gloss) in &hint.variants {
            let (painted, _) = paint_keys(keys, style, false);
            out.push_str(&format!("  {painted}\n"));
            if !gloss.is_empty() {
                out.push_str(&format!("  {}\n", style.described(gloss)));
            }
        }
    }

    for note in &hint.notes {
        out.push_str(&format!("  {}\n", style.gloss(note)));
    }

    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_answer() {
        let h = parse("gg\nmove to the first line");
        assert_eq!(h.keys, "gg");
        assert_eq!(h.gloss.as_deref(), Some("move to the first line"));
        assert!(h.variants.is_empty());
    }

    #[test]
    fn strips_markdown_the_model_sneaks_in() {
        assert_eq!(parse("`gg`").keys, "gg");
        assert_eq!(parse("**:wq**").keys, ":wq");
        assert_eq!(parse("```\ngg\n```").keys, "gg");
        assert_eq!(parse("$ vim file.txt").keys, "vim file.txt");
    }

    #[test]
    fn collects_variants_with_any_dash() {
        let h = parse("gg\nfirst line\nG - last line\n:42 — line 42");
        assert_eq!(h.variants.len(), 2);
        assert_eq!(h.variants[0], ("G".to_string(), "last line".to_string()));
        assert_eq!(h.variants[1], (":42".to_string(), "line 42".to_string()));
    }

    #[test]
    fn a_variant_on_line_two_is_not_a_gloss() {
        let h = parse("gg\nG - last line");
        assert_eq!(h.gloss, None);
        assert_eq!(h.variants.len(), 1);
    }

    #[test]
    fn extra_prose_becomes_notes() {
        let h = parse("gg\nfirst line\nthis also works in visual mode");
        assert_eq!(h.notes, vec!["this also works in visual mode"]);
    }

    #[test]
    fn empty_input_does_not_panic() {
        assert_eq!(parse("").keys, "");
    }

    #[test]
    fn style_off_emits_no_escapes() {
        let s = Style { color: false };
        assert_eq!(s.keys("gg"), "gg");
        let s = Style { color: true };
        assert!(s.keys("gg").contains("\x1b["));
    }

    #[test]
    fn recognises_special_keys() {
        assert_eq!(key_token("<Esc>gg"), Some(("Esc", 5)));
        assert_eq!(key_token("<CR>"), Some(("CR", 4)));
        assert_eq!(key_token("<C-w>v"), Some(("C-w", 5)));
        assert_eq!(key_token("<S-Tab>"), Some(("S-Tab", 7)));
        assert_eq!(key_token("gg"), None);
    }

    #[test]
    fn vim_indent_commands_are_not_keys() {
        // `<<` and `>>` are real vim commands, not notation
        assert_eq!(key_token("<<"), None);
        assert_eq!(key_token(">>"), None);
        let out = render(&parse("<<"), &Style { color: false });
        assert!(out.contains("  <<\n"), "{out}");
    }

    #[test]
    fn named_keys_are_upper_cased_but_chords_keep_their_case() {
        assert_eq!(badge_text("Esc"), "[ESC]");
        assert_eq!(badge_text("space"), "[SPACE]");
        assert_eq!(badge_text("leader"), "[LEADER]");
        // <C-w> and <C-W> are different commands, so case must survive
        assert_eq!(badge_text("C-w"), "[C-w]");
        assert_eq!(badge_text("C-W"), "[C-W]");
    }

    #[test]
    fn badges_every_special_key_not_just_a_leading_esc() {
        let out = render(&parse("<Esc>:%s/a/b/g<CR>"), &Style { color: false });
        assert!(out.contains("  [ESC]:%s/a/b/g[CR]\n"), "{out}");
    }

    #[test]
    fn badges_meta_keys_mid_sequence() {
        for (raw, want) in [
            ("<C-w>v", "  [C-w]v\n"),
            ("<Space>ff", "  [SPACE]ff\n"),
            ("<Up>", "  [UP]\n"),
            ("<leader>w", "  [LEADER]w\n"),
            ("d<Right>", "  d[RIGHT]\n"),
        ] {
            let out = render(&parse(raw), &Style { color: false });
            assert!(out.contains(want), "{raw} -> {out}");
        }
    }

    #[test]
    fn esc_only_answer_is_just_the_badge() {
        // "how do I leave insert mode" -> the answer IS <Esc>
        let out = render(&parse("<Esc>"), &Style { color: false });
        assert!(out.contains("  [ESC]\n"), "{out}");
    }

    #[test]
    fn a_space_after_a_key_is_dropped() {
        let out = render(&parse("<Esc> gg"), &Style { color: false });
        assert!(out.contains("  [ESC]gg\n"), "{out}");
    }

    #[test]
    fn a_real_space_inside_a_command_survives() {
        let out = render(&parse("<Esc>:e filename"), &Style { color: false });
        assert!(out.contains("  [ESC]:e filename\n"), "{out}");
    }

    #[test]
    fn badge_is_coloured_separately_from_the_keys() {
        let out = render(&parse("<Esc>gg"), &Style { color: true });
        assert!(
            out.contains("\x1b[1;38;5;214m[ESC]"),
            "badge colour missing: {out:?}"
        );
        assert!(
            out.contains("\x1b[1;38;5;51mgg"),
            "keys colour missing: {out:?}"
        );
    }

    #[test]
    fn each_variant_gets_its_own_two_lines() {
        let h = parse("<Esc>gg\nfirst line\n<Esc>G - last line\ndd - delete a line");
        let out = render(&h, &Style { color: false });
        assert!(out.contains("  [ESC]G\n  <last line>\n"), "{out}");
        assert!(out.contains("  dd\n  <delete a line>\n"), "{out}");
    }

    #[test]
    fn lifts_the_mode_marker_out_of_the_answer() {
        let h = parse("ciw\nchange the word\nmode: INSERT");
        assert_eq!(h.mode.as_deref(), Some("INSERT"));
        // and it must not be mistaken for a gloss, variant or note
        assert_eq!(h.gloss.as_deref(), Some("change the word"));
        assert!(h.notes.is_empty());
        assert!(h.variants.is_empty());
    }

    #[test]
    fn mode_marker_is_case_insensitive_and_normalised() {
        assert_eq!(parse("ciw\nMode: insert").mode.as_deref(), Some("INSERT"));
        assert_eq!(
            parse("<C-v>\nmode:  visual block ").mode.as_deref(),
            Some("VISUAL BLOCK")
        );
    }

    #[test]
    fn no_mode_marker_means_no_mode_line() {
        let h = parse("gg\nfirst line");
        assert_eq!(h.mode, None);
        let out = render(&h, &Style { color: false });
        assert!(!out.contains("leaves you in"), "{out}");
    }

    #[test]
    fn renders_the_mode_line() {
        let out = render(
            &parse("ciw\nchange the word\nmode: INSERT"),
            &Style { color: false },
        );
        assert!(out.contains("→ leaves you in INSERT"), "{out}");
    }

    #[test]
    fn gloss_is_bracketed_so_it_is_not_mistaken_for_keys() {
        let out = render(
            &parse("gg\nmove to the first line"),
            &Style { color: false },
        );
        assert!(out.contains("  <move to the first line>\n"), "{out}");
    }

    #[test]
    fn gloss_loses_a_trailing_period_inside_the_brackets() {
        let out = render(&parse("gg\nGo to the first line."), &Style { color: false });
        assert!(out.contains("<Go to the first line>"), "{out}");
    }

    #[test]
    fn each_mode_family_gets_its_own_colour() {
        let insert = mode_color("INSERT");
        let visual = mode_color("VISUAL");
        assert_ne!(insert, visual);
        assert_ne!(insert, mode_color("NORMAL"));
        // sub-modes share their family colour
        assert_eq!(visual, mode_color("VISUAL BLOCK"));
        assert_eq!(visual, mode_color("VISUAL LINE"));
    }

    #[test]
    fn recovers_variants_split_over_two_lines() {
        // Real output from gpt-5.6-luna for "how to indent a section?" — the
        // model put each variant's description on its own line.
        let h = parse(
            "<Esc>Vjj>\nSelect lines, then indent right\n\
             <Esc>Vjj<\nSelect lines, then indent left",
        );
        assert_eq!(h.keys, "<Esc>Vjj>");
        assert_eq!(h.gloss.as_deref(), Some("Select lines, then indent right"));
        assert_eq!(
            h.variants,
            vec![(
                "<Esc>Vjj<".to_string(),
                "Select lines, then indent left".to_string()
            )]
        );
        // nothing may fall through to raw, uncoloured notes
        assert!(h.notes.is_empty(), "{:?}", h.notes);
    }

    #[test]
    fn two_line_variants_render_coloured_and_bracketed() {
        let h = parse(
            "<Esc>Vjj>\nSelect lines, then indent right\n\
             <Esc>Vjj<\nSelect lines, then indent left",
        );
        let out = render(&h, &Style { color: false });
        assert!(out.contains("  [ESC]Vjj>\n"), "{out}");
        assert!(out.contains("<Select lines, then indent right>"), "{out}");
        assert!(
            out.contains("  [ESC]Vjj<\n  <Select lines, then indent left>\n"),
            "{out}"
        );
    }

    #[test]
    fn tells_keystrokes_from_prose() {
        for keys in ["<Esc>Vjj<", ":wq", "gg", "ciw", ">>", "dG", "yyp"] {
            assert!(looks_like_keys(keys), "{keys} should read as keys");
        }
        for prose in [
            "Select lines, then indent left",
            "indent",
            "delete the line",
            "move to the first line",
        ] {
            assert!(!looks_like_keys(prose), "{prose} should read as prose");
        }
    }

    #[test]
    fn a_trailing_keys_line_with_no_description_still_renders() {
        let h = parse("gg\nfirst line\nG");
        assert_eq!(h.variants, vec![("G".to_string(), String::new())]);
        let out = render(&h, &Style { color: false });
        assert!(out.contains("  G\n"), "{out}");
        assert!(h.notes.is_empty());
    }

    #[test]
    fn one_line_variants_still_work() {
        let h = parse("gg\nfirst line\nG - last line\n:42 - line 42");
        assert_eq!(h.variants.len(), 2);
        let out = render(&h, &Style { color: false });
        assert!(out.contains("<last line>"), "{out}");
    }

    // --- the tagged contract ------------------------------------------------

    #[test]
    fn tagged_answer_parses_without_any_guessing() {
        let h = parse(
            "keys: <Esc>ciw\n\
             gloss: change the word under the cursor\n\
             mode: INSERT\n\
             keys: <Esc>caw\n\
             gloss: change the word and its trailing space",
        );
        assert_eq!(h.keys, "<Esc>ciw");
        assert_eq!(h.gloss.as_deref(), Some("change the word under the cursor"));
        assert_eq!(h.mode.as_deref(), Some("INSERT"));
        assert_eq!(
            h.variants,
            vec![(
                "<Esc>caw".to_string(),
                "change the word and its trailing space".to_string()
            )]
        );
        assert!(h.notes.is_empty());
    }

    #[test]
    fn a_variants_mode_is_never_reported_as_the_headlines() {
        // Real output shape from gpt-5.6-luna: the mode line followed the
        // *second* entry, and must not be pinned on the first.
        let h = parse(
            "keys: <Esc>={motion}\n\
             gloss: indent the text covered by a motion\n\
             keys: <Esc>V{motion}>\n\
             gloss: select lines, then indent them\n\
             mode: VISUAL LINE",
        );
        assert_eq!(h.keys, "<Esc>={motion}");
        assert_eq!(h.mode, None, "headline must not inherit a variant's mode");
        let out = render(&h, &Style { color: false });
        assert!(!out.contains("leaves you in"), "{out}");
    }

    #[test]
    fn the_headlines_own_mode_is_kept() {
        let h = parse(
            "keys: <Esc>ciw\ngloss: change a word\nmode: INSERT\nkeys: x\ngloss: delete a char",
        );
        assert_eq!(h.mode.as_deref(), Some("INSERT"));
    }

    #[test]
    fn tagged_variants_need_no_separator_so_pipes_survive() {
        // A `|` separator would have split this ex-command in half.
        let h = parse("keys: :%!sort | uniq\ngloss: sort and dedupe the file");
        assert_eq!(h.keys, ":%!sort | uniq");
        assert_eq!(h.gloss.as_deref(), Some("sort and dedupe the file"));
    }

    #[test]
    fn tagged_mode_is_normalised_and_tags_are_case_insensitive() {
        let h = parse("Keys: <C-v>\nGLOSS: select a rectangle\nMode: visual block");
        assert_eq!(h.keys, "<C-v>");
        assert_eq!(h.gloss.as_deref(), Some("select a rectangle"));
        assert_eq!(h.mode.as_deref(), Some("VISUAL BLOCK"));
    }

    #[test]
    fn untagged_prose_in_a_tagged_answer_is_discarded() {
        // This is the class of bug the contract exists to prevent: stray lines
        // must never reach the screen as unstyled text.
        let h = parse(
            "Sure, here is how:\n\
             keys: gg\n\
             gloss: first line\n\
             Hope that helps!",
        );
        assert_eq!(h.keys, "gg");
        assert_eq!(h.gloss.as_deref(), Some("first line"));
        assert!(h.notes.is_empty(), "{:?}", h.notes);
        assert!(h.variants.is_empty(), "{:?}", h.variants);
    }

    #[test]
    fn tagged_values_are_stripped_of_markdown() {
        let h = parse("keys: `gg`\ngloss: **first line**");
        assert_eq!(h.keys, "gg");
        assert_eq!(h.gloss.as_deref(), Some("first line"));
    }

    #[test]
    fn note_tags_carry_explain_output() {
        let h = parse("keys: dG\ngloss: delete to end\nnote: G moves to the last line\nnote: dG combines them");
        assert_eq!(h.notes.len(), 2);
        assert_eq!(h.notes[0], "G moves to the last line");
    }

    #[test]
    fn a_gloss_before_any_keys_is_ignored_rather_than_crashing() {
        let h = parse("gloss: orphaned\nkeys: gg\ngloss: first line");
        assert_eq!(h.keys, "gg");
        assert_eq!(h.gloss.as_deref(), Some("first line"));
    }

    #[test]
    fn untagged_output_still_falls_back_to_shape_parsing() {
        // A local model that ignores the contract must still render.
        let h = parse("gg\nmove to the first line\nG - last line");
        assert_eq!(h.keys, "gg");
        assert_eq!(h.gloss.as_deref(), Some("move to the first line"));
        assert_eq!(h.variants.len(), 1);
    }

    #[test]
    fn the_two_line_drift_bug_is_now_structurally_impossible() {
        // The exact shape that broke before, expressed in the tagged contract.
        let h = parse(
            "keys: <Esc>Vjj>\n\
             gloss: select lines and indent right\n\
             keys: <Esc>Vjj<\n\
             gloss: select lines and indent left",
        );
        assert_eq!(h.variants.len(), 1);
        assert!(h.notes.is_empty());
        let out = render(&h, &Style { color: false });
        assert!(
            out.contains("  [ESC]Vjj<\n  <select lines and indent left>\n"),
            "{out}"
        );
    }

    #[test]
    fn keys_field_keeps_standard_notation_for_scripts() {
        // -k / piped output stays in vim notation, not the display badge
        assert_eq!(parse("<Esc>gg\nfirst line").keys, "<Esc>gg");
    }

    #[test]
    fn variants_match_the_headline_shape() {
        let h = parse("gg\nfirst line\nG - last\n<C-o> - back");
        let out = render(&h, &Style { color: false });
        // the headline is keys-then-description; variants read identically
        assert!(out.contains("  gg\n  <first line>\n"), "{out}");
        assert!(out.contains("  G\n  <last>\n"), "{out}");
        assert!(out.contains("  [C-o]\n  <back>\n"), "{out}");
    }
}
