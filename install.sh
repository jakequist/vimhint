#!/bin/sh
# vim_hint installer
#
#   curl -fsSL https://raw.githubusercontent.com/jakequist/vim_hint/main/install.sh | sh
#
# Environment:
#   VIM_HINT_INSTALL_DIR   where to put the binary (default: ~/.local/bin)
#   VIM_HINT_VERSION       a release tag such as v0.1.0 (default: latest)

set -eu

REPO="jakequist/vim_hint"
BIN="vim_hint"
INSTALL_DIR="${VIM_HINT_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${VIM_HINT_VERSION:-latest}"

# --- pretty output, but only on a terminal -----------------------------------
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    C_CYAN=$(printf '\033[38;5;51m'); C_PINK=$(printf '\033[38;5;213m')
    C_DIM=$(printf '\033[2m');        C_RED=$(printf '\033[38;5;203m')
    C_BOLD=$(printf '\033[1m');       C_OFF=$(printf '\033[0m')
else
    C_CYAN=''; C_PINK=''; C_DIM=''; C_RED=''; C_BOLD=''; C_OFF=''
fi

say()  { printf '%s\n' "$*"; }
step() { printf '%s::%s %s\n' "$C_CYAN" "$C_OFF" "$*"; }
dim()  { printf '%s%s%s\n' "$C_DIM" "$*" "$C_OFF"; }
die()  { printf '%serror:%s %s\n' "$C_RED" "$C_OFF" "$*" >&2; exit 1; }

need() { command -v "$1" >/dev/null 2>&1 || die "'$1' is required but not installed"; }

# --- work out which binary we want -------------------------------------------
detect_target() {
    os=$(uname -s)
    arch=$(uname -m)

    case "$os" in
        Darwin) os_part="apple-darwin" ;;
        Linux)  os_part="unknown-linux-musl" ;;
        *) die "unsupported OS '$os'. Build from source: cargo install --git https://github.com/$REPO" ;;
    esac

    case "$arch" in
        x86_64|amd64)  arch_part="x86_64" ;;
        arm64|aarch64) arch_part="aarch64" ;;
        *) die "unsupported architecture '$arch'. Build from source: cargo install --git https://github.com/$REPO" ;;
    esac

    printf '%s-%s' "$arch_part" "$os_part"
}

# --- download and verify ------------------------------------------------------
main() {
    need uname
    need tar
    if command -v curl >/dev/null 2>&1; then
        fetch() { curl -fsSL "$1" -o "$2" 2>/dev/null; }
    elif command -v wget >/dev/null 2>&1; then
        fetch() { wget -qO "$2" "$1" 2>/dev/null; }
    else
        die "need curl or wget"
    fi

    target=$(detect_target)
    asset="${BIN}-${target}.tar.gz"

    if [ "$VERSION" = "latest" ]; then
        base="https://github.com/$REPO/releases/latest/download"
    else
        base="https://github.com/$REPO/releases/download/$VERSION"
    fi

    printf '\n%s%s%s %sfor %s%s\n\n' "$C_BOLD" "$BIN" "$C_OFF" "$C_DIM" "$target" "$C_OFF"

    tmp=$(mktemp -d 2>/dev/null || mktemp -d -t vim_hint)
    trap 'rm -rf "$tmp"' EXIT INT TERM

    step "downloading $VERSION"
    fetch "$base/$asset" "$tmp/$asset" || die "no prebuilt binary for $target.
  Build it yourself instead:
    cargo install --git https://github.com/$REPO"

    # Checksums are best-effort: verify when we can, never block on their absence.
    if fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" 2>/dev/null; then
        step "verifying checksum"
        expected=$(grep " $asset\$" "$tmp/SHA256SUMS" | awk '{print $1}' || true)
        if [ -n "$expected" ]; then
            if command -v sha256sum >/dev/null 2>&1; then
                actual=$(sha256sum "$tmp/$asset" | awk '{print $1}')
            elif command -v shasum >/dev/null 2>&1; then
                actual=$(shasum -a 256 "$tmp/$asset" | awk '{print $1}')
            else
                actual=""
            fi
            if [ -n "$actual" ] && [ "$actual" != "$expected" ]; then
                die "checksum mismatch for $asset — refusing to install"
            fi
        fi
    fi

    step "installing to $INSTALL_DIR"
    tar -xzf "$tmp/$asset" -C "$tmp"
    [ -f "$tmp/$BIN" ] || die "archive did not contain '$BIN'"

    mkdir -p "$INSTALL_DIR"
    # Write to a temp name first so we never leave a half-written binary behind.
    cp "$tmp/$BIN" "$INSTALL_DIR/.$BIN.new"
    chmod +x "$INSTALL_DIR/.$BIN.new"
    mv -f "$INSTALL_DIR/.$BIN.new" "$INSTALL_DIR/$BIN"

    installed=$("$INSTALL_DIR/$BIN" --version 2>/dev/null || echo "$BIN")

    printf '\n  %s%s%s installed\n' "$C_PINK" "$installed" "$C_OFF"

    case ":${PATH}:" in
        *":$INSTALL_DIR:"*)
            printf '\n  try it:\n    %s%s "how to navigate to the top"%s\n\n' "$C_CYAN" "$BIN" "$C_OFF"
            ;;
        *)
            printf '\n  %s%s is not on your PATH.%s Add this to your shell profile:\n\n' \
                "$C_DIM" "$INSTALL_DIR" "$C_OFF"
            # $PATH must stay literal here -- this line is meant to be pasted
            # into a shell profile, not expanded now.
            # shellcheck disable=SC2016
            printf '    export PATH="%s:$PATH"\n\n' "$INSTALL_DIR"
            ;;
    esac

    dim "  Then set a key:  export OPENAI_API_KEY=sk-...   (or ANTHROPIC_API_KEY)"
    printf '\n'
}

main "$@"
