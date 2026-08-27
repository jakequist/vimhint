# vimhint

Ask a quick vim question in your shell, get the keystrokes back. Nothing else.

![vimhint in action](https://raw.githubusercontent.com/jakequist/vimhint/main/docs/demo.gif)

```console
$ vimhint "how to navigate to the top"

  [ESC]gg
  <jump to the first line>

$ vimhint "how to change files"

  [ESC]:e {file}
  <open another file in the current window>

  [ESC]:bn
  <next buffer>
  [ESC]:bp
  <previous buffer>
```

Special keys are badged in amber and the literal keystrokes stay cyan, so you
can see at a glance where a key press ends and typed characters begin:

```console
$ vimhint "how to split the window vertically"

  [ESC][C-w]v
  <split the current window vertically>
```

That covers every key in vim notation — `[ESC]`, `[CR]`, `[TAB]`, `[SPACE]`,
`[UP]`, `[C-w]`, `[LEADER]` and the rest. Named keys are upper-cased for
contrast; modifier chords keep their exact case, because `<C-w>` and `<C-W>` are
two different commands in vim.

When keys leave you somewhere other than normal mode, it says so — because
knowing *which mode you just landed in* is most of what makes vim confusing:

```console
$ vimhint "how to change the word under the cursor"

  [ESC]ciw
  <change the word under the cursor>
  → leaves you in INSERT
```

Descriptions are wrapped in `<angle brackets>` and dimmed, so it is always
obvious what you type and what you merely read. Each mode has its own colour.

## Modes, offline

Modes are half the battle, and that half needs no LLM:

```console
$ vimhint modes

  vim modes   [ESC] always takes you back to NORMAL

  NORMAL  the hub — every key is a command, not text
    i      insert before the cursor  → INSERT
    v      select characters         → VISUAL
    [C-v]  select a rectangle        → VISUAL BLOCK
    :      type an ex command        → COMMAND
    ...

  Lost? Press [ESC] twice and you are in NORMAL mode.
```

No key, no network, no spinner — it is a local table, so it answers instantly
and works offline.

You already know vim. You just forgot the one thing. This is for that.

It uses **your** API key — there is no server in the middle, no account, and no
telemetry. A question goes straight from your terminal to the provider you
already pay for.

---

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/jakequist/vimhint/main/install.sh | sh
```

Installs a single static binary to `~/.local/bin`. Checksums are verified before
anything is written. Set `VIMHINT_INSTALL_DIR` to put it somewhere else.

<details>
<summary>Other ways</summary>

```sh
# with cargo
cargo install --git https://github.com/jakequist/vimhint

# from source
git clone https://github.com/jakequist/vimhint && cd vimhint
cargo install --path .
```

Prebuilt binaries: macOS (arm64, x86_64) and Linux (arm64, x86_64, static musl).
</details>

Then point it at a key:

```sh
export OPENAI_API_KEY=sk-...        # or ANTHROPIC_API_KEY
```

That is the whole setup.

---

## Why it is fast

Speed was the point. A hint you wait on is a hint you stop asking for.

| | |
|---|---|
| Startup | **~4 ms** |
| Repeat question | **~4 ms** (cached on disk) |
| New question | one API round trip — usually 1–4 s |
| Binary | 1.6 MB, no runtime, no interpreter |
| Dependencies | three: `ureq`, `serde_json`, `libc` |

The only thing between you and the model is one HTTP request. Answers are cached
by question, so asking the same thing twice never costs a second call.

While that request is in flight you get a spinner that pulses through a colour
gradient and starts showing elapsed seconds once it has been waiting a while —
so you always know whether it is thinking or hung.

---

## Usage

```console
$ vimhint how do i quit                 # quotes are optional
$ echo "how to sort lines" | vimhint    # reads stdin too
```

```
-e, --explain        add a few lines of why it works
-k, --keys           print only the keystrokes (good for scripts)
-c, --copy           copy the keystrokes to the clipboard
-m, --model <name>   override the model
-p, --provider <p>   openai | anthropic
    --no-cache       skip the local answer cache
    --clear-cache    delete every cached answer
    --no-color       plain output
    --debug          show provider, model and timing on stderr
```

`-k` and piped output stay in standard vim notation (`<Esc>gg`, not `[ESC]gg`) —
the badge is a terminal presentation, so scripts get something conventional:

```sh
# yank the answer straight into your clipboard
vimhint -k "how to reindent the whole file" | pbcopy
```

`-e` when the keystrokes alone are not enough:

```console
$ vimhint -e "how to delete to end of file"

  [ESC]dG
  <delete from the cursor through the end of the file>

  [ESC]dgg
  <delete from cursor to start of file>

  d starts the deletion; G moves its endpoint to the last line
  The cursor's current line is included
```

---

## Keys and providers

The first of these that is set wins, and it picks the provider with it:

1. `VIMHINT_OPENAI_API_KEY`
2. `VIMHINT_ANTHROPIC_API_KEY`
3. `OPENAI_API_KEY`
4. `ANTHROPIC_API_KEY`

The `VIMHINT_`-prefixed ones come first so you can point this tool at a
different key — or a different provider — than everything else in your shell.
Every `VIMHINT_*` variable is also accepted spelled `VIM_HINT_*`.

Defaults: **luna** (`gpt-5.6-luna`) on OpenAI, **sonnet** (`claude-sonnet-5`) on
Anthropic. Short aliases work everywhere a model name does:

```sh
vimhint -m opus "how to record a macro"
vimhint -p anthropic "how to open a terminal split"
```

---

## Configuration

Every knob is an environment variable.

| Variable | Default | |
|---|---|---|
| `VIMHINT_PROVIDER` | auto | force `openai` or `anthropic` |
| `VIMHINT_MODEL` | per provider | any model id, or an alias |
| `VIMHINT_BASE_URL` | provider default | any OpenAI-compatible server |
| `VIMHINT_FLAVOR` | `vim` | set `nvim` for Neovim-native answers |
| `VIMHINT_MAX_TOKENS` | `500` | |
| `VIMHINT_TIMEOUT` | `30` | seconds |
| `VIMHINT_SYSTEM_PROMPT` | built in | replace the prompt entirely |
| `VIMHINT_EXTRA_BODY` | — | JSON merged into the request body |
| `VIMHINT_CACHE_DIR` | `~/.cache/vimhint` | |
| `VIMHINT_CACHE_TTL` | 30 days | seconds; `0` never expires |
| `VIMHINT_NO_SPINNER` | — | |
| `VIMHINT_NO_COLOR` / `NO_COLOR` | — | |

`VIMHINT_EXTRA_BODY` is the escape hatch for anything this tool does not model:

```sh
export VIMHINT_EXTRA_BODY='{"reasoning_effort":"low"}'
```

### Local and self-hosted models

`VIMHINT_BASE_URL` accepts any OpenAI-compatible endpoint, so Ollama, LM Studio,
vLLM, OpenRouter and friends all work:

```sh
export VIMHINT_BASE_URL=http://localhost:11434/v1
export VIMHINT_OPENAI_API_KEY=ollama   # required, ignored by Ollama
export VIMHINT_MODEL=qwen2.5-coder
```

Now nothing leaves the machine.

---

## Design notes

A few decisions that are the whole product:

**The model answers in a tagged contract, not free text.** Every line it returns
is `keys:`, `gloss:`, `mode:` or `note:`, and anything untagged is discarded:

```
keys: <Esc>ciw
gloss: change the word under the cursor
mode: INSERT
keys: <Esc>caw
gloss: change the word and its trailing space
```

The pair repeats — the first is the answer, the rest are variants. That means
there is no separator to escape (an ex-command containing `|` survives intact)
and no guessing what a line is. Earlier versions inferred structure from the
*shape* of each line, and drifted formatting silently rendered as unstyled grey
text. Tagged lines make that class of bug structurally impossible, while staying
plain text — so it still works against any provider or local model, which a
provider-specific JSON schema would not.

**The prompt does the work.** Beyond the format, the model is told to give the
shortest thing a proficient user would type — no prose, no markdown, no "you
can". Most of the value here is refusing to say more.

**The mode you land in is part of the answer.** A hint that ends in a different
mode than it started is the classic way to get lost, so the model reports the
resulting mode and it is rendered in that mode's colour — but only when it is
not normal mode, so the common case stays a single line.

**Special keys are found, not guessed.** The badge renderer parses vim notation
out of the answer, and it is deliberately strict: `<<` and `>>` are real indent
commands, so they are never mistaken for key notation.

**The mode prefix is a model decision, not a string prepend.** Answers that only
work from normal mode are prefixed with `<Esc>`, rendered as an amber `[ESC]`
badge, so the hint is safe to type from wherever you are. But that prefix is
decided per answer, because blanket-prefixing would be wrong: `<Esc>` *breaks*
insert-mode chords like `<C-n>` and `<C-r>"`, and it is meaningless on a shell
command or a vimrc line. Asking how to leave insert mode gives you `[ESC]`, not
`[ESC][ESC]`.

**It still distrusts what it gets back.** Models sprinkle backticks in even when
told not to, so every tagged value is cleaned before rendering, and a model that
ignores the contract completely falls back to shape-based parsing rather than
breaking. What you see is never raw model output pasted to your terminal.

**Piped output is plain.** Colour and layout only happen on a TTY. `vimhint ... > file`
and `| grep` behave, and `-k` gives you just the keystrokes for scripts.

**Failures say what to do.** A rejected key names the variable it came from. An
unknown model suggests `--model`. A timeout tells you which variable raises it.

---

## Privacy

Your question goes to whichever provider your key belongs to, and nowhere else.
Answers are cached in plain text under `~/.cache/vimhint` — `--clear-cache`
empties it. There is no analytics, no update check, and no network call other
than the one to your provider.

---

## Contributing

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Issues and PRs welcome. If a class of question gets a consistently bad answer,
that is a prompt bug worth reporting — paste the question and what came back.

## License

MIT
