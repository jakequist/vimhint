//! The offline mode map. No API call, no key required — this is the one vim
//! question that should never need a network round trip.

use crate::ui::{paint_keys, Style};

/// (keys, what it does, mode you end up in — empty means "you stay put")
type Row = (&'static str, &'static str, &'static str);

struct Mode {
    name: &'static str,
    blurb: &'static str,
    rows: &'static [Row],
}

const MODES: &[Mode] = &[
    Mode {
        name: "NORMAL",
        blurb: "the hub — every key is a command, not text",
        rows: &[
            ("i", "insert before the cursor", "INSERT"),
            ("a", "insert after the cursor", "INSERT"),
            ("o", "open a line below", "INSERT"),
            ("v", "select characters", "VISUAL"),
            ("V", "select whole lines", "VISUAL LINE"),
            ("<C-v>", "select a rectangle", "VISUAL BLOCK"),
            ("R", "overwrite as you type", "REPLACE"),
            (":", "type an ex command", "COMMAND"),
        ],
    },
    Mode {
        name: "INSERT",
        blurb: "what you type goes into the buffer",
        rows: &[
            ("<Esc>", "leave insert mode", "NORMAL"),
            ("<C-o>", "run one normal command, then come back", ""),
            ("<C-r>", "then 0 or \" to insert a register", ""),
        ],
    },
    Mode {
        name: "VISUAL",
        blurb: "a selection is live; operators act on all of it",
        rows: &[
            ("d", "delete the selection", "NORMAL"),
            ("y", "yank the selection", "NORMAL"),
            ("c", "change the selection", "INSERT"),
            ("o", "jump to the other end of it", ""),
            ("<Esc>", "cancel the selection", "NORMAL"),
        ],
    },
    Mode {
        name: "COMMAND",
        blurb: "the : line — :w, :q, :s/old/new/g",
        rows: &[
            ("<CR>", "run the command", "NORMAL"),
            ("<Esc>", "cancel it", "NORMAL"),
            ("<C-r>", "paste a register into the line", ""),
        ],
    },
    Mode {
        name: "REPLACE",
        blurb: "typing overwrites what is already there",
        rows: &[("<Esc>", "leave replace mode", "NORMAL")],
    },
];

/// Render the whole map. Widths are computed from the *painted* key column so
/// the badges do not knock the alignment out.
pub fn render(style: &Style) -> String {
    let mut out = String::new();

    let (esc, _) = paint_keys("<Esc>", style, true);
    out.push_str(&format!(
        "\n  {}   {} {}\n",
        style.accent("vim modes"),
        esc,
        style.gloss("always takes you back to NORMAL")
    ));

    for mode in MODES {
        out.push_str(&format!(
            "\n  {}  {}\n",
            style.mode(mode.name),
            style.gloss(mode.blurb)
        ));

        let painted: Vec<(String, usize, &Row)> = mode
            .rows
            .iter()
            .map(|row| {
                let (text, w) = paint_keys(row.0, style, true);
                (text, w, row)
            })
            .collect();
        let key_col = painted.iter().map(|(_, w, _)| *w).max().unwrap_or(0);
        let desc_col = mode
            .rows
            .iter()
            .map(|r| r.1.chars().count())
            .max()
            .unwrap_or(0);

        for (text, w, row) in &painted {
            let key_pad = " ".repeat(key_col - w);
            if row.2.is_empty() {
                out.push_str(&format!("    {text}{key_pad}  {}\n", style.gloss(row.1)));
            } else {
                let desc_pad = " ".repeat(desc_col - row.1.chars().count());
                out.push_str(&format!(
                    "    {text}{key_pad}  {}{desc_pad}  {} {}\n",
                    style.gloss(row.1),
                    style.dim("→"),
                    style.mode(row.2)
                ));
            }
        }
    }

    out.push_str(&format!(
        "\n  {} {} {}\n\n",
        style.gloss("Lost? Press"),
        esc,
        style.gloss("twice and you are in NORMAL mode.")
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_covers_every_mode_and_needs_no_network() {
        let out = render(&Style { color: false });
        for mode in ["NORMAL", "INSERT", "VISUAL", "COMMAND", "REPLACE"] {
            assert!(out.contains(mode), "missing {mode}");
        }
    }

    #[test]
    fn keys_in_the_map_are_badged() {
        let out = render(&Style { color: false });
        assert!(out.contains("[ESC]"), "{out}");
        assert!(out.contains("[C-v]"), "{out}");
    }

    #[test]
    fn descriptions_never_contain_raw_key_notation() {
        // raw <...> in a description would render unbadged and look broken
        for mode in MODES {
            for (_, desc, _) in mode.rows {
                assert!(!desc.contains('<'), "raw notation in {desc:?}");
            }
            assert!(
                !mode.blurb.contains('<'),
                "raw notation in {:?}",
                mode.blurb
            );
        }
    }
}
