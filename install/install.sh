#!/bin/sh
# Mandor installer for macOS and Linux.
#
#   curl -fsSL https://raw.githubusercontent.com/kele-dev/mandor-dev/main/install/install.sh | sh
#
# Settings (environment variables):
#   MANDOR_VERSION      explicit tag, e.g. v0.1.1 (default: Latest, only if on the 0.1.x line)
#   MANDOR_INSTALL_DIR  where to put the binary (default: ~/.local/bin)
#   GITHUB_TOKEN        optional token for the GitHub API rate limit (also GH_TOKEN, or `gh auth token`)
#   MANDOR_NO_MODIFY_PATH  set to leave your shell profile alone
#   NO_COLOR            set to turn colors off
#   MANDOR_INSTALL_FROM local folder that stands in for GitHub (tests only)
#
# The installer never asks questions and never uses sudo. It writes the binary and, when
# the folder is not on PATH yet, one line in your shell profile.

set -eu

REPO="kele-dev/mandor-dev"
API="https://api.github.com/repos/$REPO"
BIN="mandor"

# ---------- output ----------------------------------------------------------

if [ -t 2 ] && [ -z "${NO_COLOR:-}" ]; then
    C_ACCENT=$(printf '\033[38;5;173m')
    C_GREEN=$(printf '\033[32m')
    C_YELLOW=$(printf '\033[33m')
    C_RED=$(printf '\033[31m')
    C_DIM=$(printf '\033[2m')
    C_BOLD=$(printf '\033[1m')
    C_RESET=$(printf '\033[0m')
else
    C_ACCENT='' C_GREEN='' C_YELLOW='' C_RED='' C_DIM='' C_BOLD='' C_RESET=''
fi

banner() {
    # A mandor (site foreman) in a hard hat. The foreman gives the orders, the workers do the work.
    _tag='one CLI gives the orders, the others do the work'
    printf '\n'
    printf '%s%s%s%smandor%s installer\n' "$C_ACCENT" '     .---.      ' "$C_RESET" "$C_BOLD" "$C_RESET"
    printf '%s%s%s%s%s%s\n' "$C_ACCENT" '   _/_____\_    ' "$C_RESET" "$C_DIM" "$_tag" "$C_RESET"
    printf '%s%s%s%sgithub.com/%s%s\n' "$C_ACCENT" '     (o o)      ' "$C_RESET" "$C_DIM" "$REPO" "$C_RESET"
    printf '%s%s%s\n' "$C_ACCENT" '    /|_-_|\     ' "$C_RESET"
    printf '\n'
}

step() { printf '%s>%s %s\n' "$C_GREEN" "$C_RESET" "$*"; }
warn() { printf '%s!%s %s\n' "$C_YELLOW" "$C_RESET" "$*"; }
fail() {
    printf '%s✗%s %s\n' "$C_RED" "$C_RESET" "$*" >&2
    exit 1
}

# ---------- helpers ---------------------------------------------------------

need() { command -v "$1" >/dev/null 2>&1 || fail "'$1' is needed but was not found"; }

TOKEN="${GITHUB_TOKEN:-${GH_TOKEN:-}}"
if [ -z "$TOKEN" ] && command -v gh >/dev/null 2>&1; then
    TOKEN=$(gh auth token 2>/dev/null || true)
fi

# fetch URL OUTFILE [ACCEPT]
fetch() {
    if [ -n "${MANDOR_INSTALL_FROM:-}" ]; then
        case "$1" in
            */releases/latest | */releases/tags/*) cp "$MANDOR_INSTALL_FROM/release.json" "$2" ;;
            *) cp "$MANDOR_INSTALL_FROM/${1##*/}" "$2" ;;
        esac
        return
    fi
    _accept="${3:-application/vnd.github+json}"
    if [ -n "$TOKEN" ]; then
        curl -fsSL --proto '=https' --tlsv1.2 -H "Accept: $_accept" \
            -H "Authorization: Bearer $TOKEN" -o "$2" "$1"
    else
        curl -fsSL --proto '=https' --tlsv1.2 -H "Accept: $_accept" -o "$2" "$1"
    fi
}

# Prints the API URL of the asset named $2 in the release JSON file $1.
# GitHub lists each asset as "url", "id", "node_id", "name", in that order.
asset_url() {
    awk -v want="$2" '
        /"url": *"https:\/\/api\.github\.com\/repos\/.*\/releases\/assets\/[0-9]+"/ {
            u = $0; sub(/.*"url": *"/, "", u); sub(/".*/, "", u)
        }
        /"name": *"/ && u != "" {
            n = $0; sub(/.*"name": *"/, "", n); sub(/".*/, "", n)
            if (n == want) { print u; exit }
            u = ""
        }' "$1"
}

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    elif command -v openssl >/dev/null 2>&1; then
        openssl dgst -sha256 "$1" | awk '{print $NF}'
    else
        echo ""
    fi
}

tilde() { case "$1" in "$HOME"/*) printf '~%s' "${1#"$HOME"}" ;; *) printf '%s' "$1" ;; esac; }

# ---------- main ------------------------------------------------------------

banner
[ -n "${MANDOR_INSTALL_FROM:-}" ] || need curl
need tar
need uname
need mktemp

os=$(uname -s)
arch=$(uname -m)
case "$os" in
    Darwin) os_name="macOS"; os_part="apple-darwin" ;;
    Linux) os_name="Linux"; os_part="unknown-linux-gnu" ;;
    MINGW* | MSYS* | CYGWIN*) fail "on Windows, use the PowerShell installer or the MSI (see the README)" ;;
    *) fail "unsupported system: $os" ;;
esac
case "$arch" in
    x86_64 | amd64) arch_part="x86_64" ;;
    arm64 | aarch64) arch_part="aarch64" ;;
    *) fail "unsupported CPU: $arch" ;;
esac
# A shell under Rosetta reports x86_64 on Apple silicon; the native build is faster.
if [ "$os" = "Darwin" ] && [ "$arch_part" = "x86_64" ] &&
    [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = "1" ]; then
    arch_part="aarch64"
fi
target="$arch_part-$os_part"
step "detected $os_name ($target)"

tmp=$(mktemp -d 2>/dev/null || mktemp -d -t mandor)
trap 'rm -rf "$tmp"' EXIT INT TERM

if [ -n "${MANDOR_VERSION:-}" ]; then
    printf '%s\n' "$MANDOR_VERSION" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' ||
        fail "MANDOR_VERSION must be a release tag such as v0.1.1"
    rel_url="$API/releases/tags/$MANDOR_VERSION"
else
    rel_url="$API/releases/latest"
fi
if ! fetch "$rel_url" "$tmp/release.json" 2>/dev/null; then
    if [ -z "$TOKEN" ]; then
        fail "could not read the release from GitHub. If the API rate limit was hit, set GITHUB_TOKEN or sign in with 'gh auth login'"
    fi
    fail "could not read the release from GitHub (${MANDOR_VERSION:-latest})"
fi
tag=$(sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' "$tmp/release.json" | head -n 1)
[ -n "$tag" ] || fail "the release has no tag"
if [ -n "${MANDOR_VERSION:-}" ]; then
    [ "$tag" = "$MANDOR_VERSION" ] || fail "expected $MANDOR_VERSION, got $tag"
    step "release: $tag"
else
    printf '%s\n' "$tag" | grep -Eq '^v0\.1\.[1-9][0-9]*$' ||
        fail "GitHub Latest ($tag) is not a Mandor 0.1.x patch. Set MANDOR_VERSION to an explicit release tag"
    step "latest release: $tag"
fi

archive="mandor-cli-$target.tar.xz"
url=$(asset_url "$tmp/release.json" "$archive")
[ -n "$url" ] || fail "release $tag has no mandor build for $target (releases from before the Mandor name have none)"
step "downloading $archive"
fetch "$url" "$tmp/$archive" application/octet-stream || fail "download failed"

sum_url=$(asset_url "$tmp/release.json" "$archive.sha256")
if [ -n "$sum_url" ]; then
    fetch "$sum_url" "$tmp/$archive.sha256" application/octet-stream 2>/dev/null ||
        fail "could not download the checksum for $archive. Nothing was installed"
    want=$(awk '{print $1; exit}' "$tmp/$archive.sha256")
    got=$(sha256_of "$tmp/$archive")
    [ -n "$got" ] ||
        fail "no sha256 tool found (need sha256sum, shasum or openssl); checksum could not be verified. Nothing was installed"
    [ "$want" = "$got" ] ||
        fail "checksum does not match, the download may be damaged. Nothing was installed"
    step "checksum verified"
else
    fail "no checksum file for $archive in release $tag; not installing unverified"
fi

mkdir -p "$tmp/x"
tar -xJf "$tmp/$archive" -C "$tmp/x" 2>/dev/null || tar -xf "$tmp/$archive" -C "$tmp/x" ||
    fail "could not unpack $archive (is xz installed?)"
src=$(find "$tmp/x" -type f -name "$BIN" | head -n 1)
[ -n "$src" ] || fail "the archive has no '$BIN' binary"

dir="${MANDOR_INSTALL_DIR:-$HOME/.local/bin}"
case "$dir" in
    "~") dir="$HOME" ;;
    "~/"*) dir="$HOME/${dir#"~/"}" ;;
esac
case "$dir" in
    *'
'*) fail "MANDOR_INSTALL_DIR must not contain a line break" ;;
esac
mkdir -p "$dir" || fail "could not create $(tilde "$dir")"
[ -w "$dir" ] || fail "$(tilde "$dir") is not writable. Set MANDOR_INSTALL_DIR to a folder you own"
dest="$dir/$BIN"
cp "$src" "$dest.new" && chmod 755 "$dest.new" && mv -f "$dest.new" "$dest" ||
    fail "could not write $(tilde "$dest")"
step "installed $(tilde "$dest")"

case ":$PATH:" in
    *":$dir:"*) ;;
    *)
        shell_name=$(basename "${SHELL:-sh}")
        case "$shell_name" in
            zsh) rc="$HOME/.zshrc" ;;
            bash) if [ "$os" = "Darwin" ]; then rc="$HOME/.bash_profile"; else rc="$HOME/.bashrc"; fi ;;
            fish) rc="$HOME/.config/fish/config.fish" ;;
            *) rc="$HOME/.profile" ;;
        esac
        # Escape the folder so the profile does not expand $dir (a $(...) or backtick would run).
        if [ "$shell_name" = "fish" ]; then
            esc_dir=$(printf '%s\n' "$dir" | LC_ALL=C sed 's/[\\"$]/\\&/g')
            line="fish_add_path \"$esc_dir\""
        else
            esc_dir=$(printf '%s\n' "$dir" | LC_ALL=C sed 's/[\\"$`]/\\&/g')
            line="export PATH=\"$esc_dir:\$PATH\""
        fi
        if [ -n "${MANDOR_NO_MODIFY_PATH:-}" ]; then
            warn "$(tilde "$dir") is not on your PATH. add this line to $(tilde "$rc"):"
            printf '    %s\n' "$line"
        elif [ -f "$rc" ] && grep -F "$line" "$rc" >/dev/null 2>&1; then
            warn "open a new terminal so $(tilde "$dir") is on your PATH"
        elif mkdir -p "$(dirname "$rc")" && printf '\n# added by the mandor installer\n%s\n' "$line" >>"$rc"; then
            step "added $(tilde "$dir") to PATH in $(tilde "$rc")"
            warn "open a new terminal, or run: . $(tilde "$rc")"
        else
            warn "could not update $(tilde "$rc"). add this line yourself:"
            printf '    %s\n' "$line"
        fi
        ;;
esac

printf '\n%sready.%s run %s%s%s to get started.\n\n' "$C_GREEN" "$C_RESET" "$C_BOLD" "'$BIN'" "$C_RESET"
