#!/bin/sh
# POSIX installer for ntsx from GitHub Releases.
# Usage: curl -fsSL https://raw.githubusercontent.com/itskreisler/ntsx/master/install.sh | sh
#
# Assets published by the release workflow:
#   Linux glibc x86_64 / aarch64 -> ntsx-linux-<arch>
#   Linux musl  x86_64 / aarch64 -> ntsx-linux-<arch>-musl
#   Windows is handled by install.ps1.
set -eu

REPO="${REPO:-itskreisler/ntsx}"
VERSION="${VERSION:-latest}"
ARCH="${ARCH:-}"
PREFIX="${PREFIX:-}"
BASE_URL="${BASE_URL:-}"
ADD_TO_PATH=1

version_explicit=0
prefix_explicit=0
if [ -n "$VERSION" ] && [ "$VERSION" != latest ]; then
  version_explicit=1
fi
if [ -n "$PREFIX" ]; then
  prefix_explicit=1
fi

die() { printf 'install.sh: %s\n' "$*" >&2; exit 1; }
info() { printf 'install.sh: %s\n' "$*"; }

usage() {
  cat <<'EOF'
Usage: sh install.sh [OPTIONS] [VERSION]

Installs the standalone ntsx binary from a GitHub Release and verifies it
against the published SHA256SUMS file.

Options:
  -v, --version VERSION   Release tag (default: latest published release)
  -a, --arch ARCH         x86_64 | aarch64 (default: detected with uname -m)
  -p, --prefix DIR        Install directory (default: /usr/bin)
      --local-bin         Install into ~/.local/bin (no root required)
  -r, --repo OWNER/REPO   GitHub repository (default: itskreisler/ntsx)
      --no-modify-path    Do not add ~/.local/bin to shell profiles
  -h, --help              Show this help

Environment: VERSION, ARCH, PREFIX, REPO, BASE_URL.
BASE_URL lets you use a mirror or a local directory (file://...) for testing.

Examples:
  curl -fsSL https://raw.githubusercontent.com/itskreisler/ntsx/master/install.sh | sh
  curl -fsSL .../install.sh | sudo sh
  curl -fsSL .../install.sh | sh -s -- --local-bin
  sh install.sh v0.1.10
  BASE_URL=file:///tmp/dist sh install.sh -p /tmp/ntsx-test
EOF
}

positional_version=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    -v|--version)
      [ "$#" -ge 2 ] || die "$1 requires VERSION"
      VERSION="$2"
      version_explicit=1
      shift 2
      ;;
    --version=*)
      VERSION="${1#*=}"
      version_explicit=1
      shift
      ;;
    -a|--arch)
      [ "$#" -ge 2 ] || die "$1 requires ARCH"
      ARCH="$2"
      shift 2
      ;;
    --arch=*)
      ARCH="${1#*=}"
      shift
      ;;
    -p|--prefix)
      [ "$#" -ge 2 ] || die "$1 requires DIR"
      PREFIX="$2"
      prefix_explicit=1
      shift 2
      ;;
    --prefix=*)
      PREFIX="${1#*=}"
      prefix_explicit=1
      shift
      ;;
    --local-bin)
      : "${HOME:?HOME is not set; use -p/--prefix}"
      PREFIX="$HOME/.local/bin"
      prefix_explicit=1
      shift
      ;;
    --no-modify-path)
      ADD_TO_PATH=0
      shift
      ;;
    -r|--repo)
      [ "$#" -ge 2 ] || die "$1 requires OWNER/REPO"
      REPO="$2"
      shift 2
      ;;
    --repo=*)
      REPO="${1#*=}"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    --)
      shift
      break
      ;;
    -*)
      die "unknown option: $1"
      ;;
    *)
      [ -z "$positional_version" ] || die "duplicate version: $1"
      positional_version="$1"
      shift
      ;;
  esac
done
if [ -n "$positional_version" ]; then
  [ "$version_explicit" -eq 0 ] || die "version specified twice (use either -v/--version or the positional argument)"
  VERSION="$positional_version"
  version_explicit=1
fi
[ "$#" -eq 0 ] || die "unexpected arguments: $*"

case "$REPO" in
  */*) ;;
  *) die "REPO must look like owner/repo: $REPO" ;;
esac

os="$(uname -s 2>/dev/null || printf 'unknown')"
[ "$os" = "Linux" ] || die "this installer supports Linux only (detected: $os); use install.ps1 on Windows"

bits="$(getconf LONG_BIT 2>/dev/null || true)"
if [ -n "$bits" ] && [ "$bits" != 64 ]; then
  die "32-bit Linux is not supported (detected LONG_BIT=$bits)"
fi

if [ -z "$ARCH" ]; then
  machine="$(uname -m)"
  case "$machine" in
    x86_64|amd64) ARCH=x86_64 ;;
    aarch64|arm64) ARCH=aarch64 ;;
    *) die "unsupported architecture: $machine (use -a/--arch)" ;;
  esac
fi
case "$ARCH" in
  x86_64|aarch64) ;;
  *) die "unsupported architecture: $ARCH (expected x86_64 or aarch64)" ;;
esac

musl=0
if command -v ldd >/dev/null 2>&1; then
  ldd_version="$(ldd --version 2>&1 || true)"
  if printf '%s' "$ldd_version" | grep -qi musl; then
    musl=1
  elif printf '%s' "$ldd_version" | grep -qi 'glibc\|gnu libc\|gnu c library'; then
    musl=0
  else
    # BusyBox ldd on Alpine may not understand --version; fall back to the loader.
    for candidate in /lib/ld-musl-*.so.1; do
      if [ -e "$candidate" ]; then
        musl=1
        break
      fi
    done
  fi
else
  for candidate in /lib/ld-musl-*.so.1; do
    if [ -e "$candidate" ]; then
      musl=1
      break
    fi
  done
fi
LIBC=glibc
SUFFIX=""
if [ "$musl" -eq 1 ]; then
  LIBC=musl
  SUFFIX="-musl"
fi
ASSET="ntsx-linux-${ARCH}${SUFFIX}"

if [ "$prefix_explicit" -eq 0 ]; then
  PREFIX=/usr/bin
  if [ ! -d "$PREFIX" ] || [ ! -w "$PREFIX" ]; then
    : "${HOME:?HOME is not set; use -p/--prefix}"
    PREFIX="$HOME/.local/bin"
    info "no write access to /usr/bin; falling back to $PREFIX"
  fi
fi
PREFIX="${PREFIX%/}"
[ -n "$PREFIX" ] || die "install directory cannot be empty"

if [ -z "$BASE_URL" ]; then
  case "$VERSION" in
    ''|latest|dev)
      BASE_URL="https://github.com/${REPO}/releases/latest/download"
      ;;
    v*)
      BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
      ;;
    *)
      BASE_URL="https://github.com/${REPO}/releases/download/v${VERSION}"
      ;;
  esac
fi
BASE_URL="${BASE_URL%/}"

fetch() {
  fetch_url="$1"
  fetch_out="$2"
  info "downloading $fetch_url"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 3 --retry-delay 1 --connect-timeout 15 -o "$fetch_out" "$fetch_url" \
      || die "failed to download $fetch_url"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -O "$fetch_out" "$fetch_url" || die "failed to download $fetch_url"
  else
    die "neither 'curl' nor 'wget' is available; install one and retry"
  fi
}

sha256_of() {
  sha_file="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$sha_file" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$sha_file" | awk '{print $1}'
  elif command -v openssl >/dev/null 2>&1; then
    openssl dgst -sha256 "$sha_file" | awk '{print $NF}'
  else
    return 1
  fi
}

tmp="$(mktemp -d)" || die "could not create a temporary directory"
tmp_target=""
cleanup() {
  rm -rf "$tmp"
  if [ -n "$tmp_target" ]; then
    rm -f "$tmp_target"
  fi
}
trap cleanup 0
trap 'exit 130' 2
trap 'exit 143' 15

fetch "$BASE_URL/SHA256SUMS" "$tmp/SHA256SUMS"
fetch "$BASE_URL/$ASSET" "$tmp/$ASSET"
[ -s "$tmp/$ASSET" ] || die "downloaded file is empty: $ASSET"

expected="$(awk -v a="$ASSET" '{ name=$NF; sub(/^\*/, "", name); if (name == a) { print $1; exit } }' "$tmp/SHA256SUMS")" \
  || die "awk is required to read SHA256SUMS"
[ -n "$expected" ] || die "$ASSET is not listed in SHA256SUMS"
[ "${#expected}" -eq 64 ] || die "invalid SHA256 for $ASSET in SHA256SUMS"
case "$expected" in
  *[!0-9a-fA-F]*) die "invalid SHA256 for $ASSET in SHA256SUMS" ;;
esac

actual="$(sha256_of "$tmp/$ASSET")" || die "no SHA-256 tool found (install coreutils, perl-digest-sha or openssl)"
expected_lc="$(printf '%s' "$expected" | tr 'A-F' 'a-f')"
actual_lc="$(printf '%s' "$actual" | tr 'A-F' 'a-f')"
[ "$actual_lc" = "$expected_lc" ] \
  || die "SHA256 mismatch for $ASSET (expected $expected_lc, got $actual_lc)"
info "verified SHA256 for $ASSET"

if [ -d "$PREFIX" ]; then
  [ -w "$PREFIX" ] || die "cannot write to $PREFIX (use --local-bin or re-run with sudo)"
else
  mkdir -p "$PREFIX" 2>/dev/null || die "cannot create $PREFIX (use --local-bin or re-run with sudo)"
fi

tmp_target="$PREFIX/.ntsx.tmp.$$"
if command -v install >/dev/null 2>&1; then
  install -m 0755 "$tmp/$ASSET" "$tmp_target" || die "could not write $tmp_target"
else
  cp "$tmp/$ASSET" "$tmp_target" || die "could not write $tmp_target"
  chmod 0755 "$tmp_target" || die "could not make $tmp_target executable"
fi
mv -f "$tmp_target" "$PREFIX/ntsx" || die "could not replace $PREFIX/ntsx"
tmp_target=""

installed_version="$("$PREFIX/ntsx" --version 2>/dev/null)" \
  || die "installed binary at $PREFIX/ntsx failed to run (linux-$ARCH, $LIBC)"
info "installed $installed_version -> $PREFIX/ntsx (linux-$ARCH, $LIBC)"

case "$PREFIX" in
  "$HOME/.local/bin")
    if [ -n "${GITHUB_PATH:-}" ] && [ -w "$GITHUB_PATH" ]; then
      printf '%s\n' "$PREFIX" >> "$GITHUB_PATH"
    fi

    in_path=0
    case ":$PATH:" in
      *":$PREFIX:"*) in_path=1 ;;
    esac

    if [ "$in_path" -eq 1 ]; then
      info "$PREFIX is already in PATH"
    elif [ "$ADD_TO_PATH" -eq 0 ]; then
      info "skipping PATH update; add $PREFIX to PATH manually"
    else
      profile=""
      already=0

      # Check the usual POSIX shell profiles first. Another installer (uv,
      # rustup, pipx, distro defaults) may already have added ~/.local/bin.
      for rel in .profile .bashrc .bash_profile .bash_login .zshrc .zshenv; do
        candidate="$HOME/$rel"
        if [ -f "$candidate" ] && grep -qF '.local/bin' "$candidate" 2>/dev/null; then
          already=1
          profile="$candidate"
          break
        fi
      done
      if [ "$already" -eq 0 ] && [ -n "${ZDOTDIR:-}" ]; then
        for rel in .zshrc .zshenv; do
          candidate="$ZDOTDIR/$rel"
          if [ -f "$candidate" ] && grep -qF '.local/bin' "$candidate" 2>/dev/null; then
            already=1
            profile="$candidate"
            break
          fi
        done
      fi
      if [ "$already" -eq 0 ] && [ -f "$HOME/.config/fish/config.fish" ] \
        && grep -qF '.local/bin' "$HOME/.config/fish/config.fish" 2>/dev/null; then
        already=1
        profile="$HOME/.config/fish/config.fish"
      fi
      if [ "$already" -eq 0 ]; then
        for candidate in "$HOME"/.config/fish/conf.d/*.fish; do
          [ -f "$candidate" ] || continue
          if grep -qF '.local/bin' "$candidate" 2>/dev/null; then
            already=1
            profile="$candidate"
            break
          fi
        done
      fi

      if [ "$already" -eq 1 ]; then
        info "$PREFIX is already referenced in $profile (open a new shell or source it)"
      else
        case "$(basename "${SHELL:-sh}")" in
          zsh)
            if [ -n "${ZDOTDIR:-}" ]; then
              profile="$ZDOTDIR/.zshrc"
            else
              profile="$HOME/.zshrc"
            fi
            ;;
          bash)
            if [ -f "$HOME/.bashrc" ]; then
              profile="$HOME/.bashrc"
            elif [ -f "$HOME/.bash_profile" ]; then
              profile="$HOME/.bash_profile"
            else
              profile="$HOME/.profile"
            fi
            ;;
          fish)
            mkdir -p "$HOME/.config/fish/conf.d" 2>/dev/null \
              || die "could not create $HOME/.config/fish/conf.d"
            profile="$HOME/.config/fish/conf.d/ntsx.fish"
            {
              printf '\n# Added by the ntsx installer\n'
              # shellcheck disable=SC2016 # literal fish variables for the generated file
              printf 'if not contains "%s" $PATH\n' "$PREFIX"
              # shellcheck disable=SC2016
              printf '    set -gx PATH "%s" $PATH\n' "$PREFIX"
              printf 'end\n'
            } >> "$profile" 2>/dev/null || die "could not update $profile"
            info "added $PREFIX to PATH in $profile"
            info "open a new fish shell or run: source \"$profile\""
            profile=""
            ;;
          *)
            if [ -f "$HOME/.profile" ]; then
              profile="$HOME/.profile"
            else
              profile="$HOME/.bashrc"
            fi
            ;;
        esac

        if [ -n "$profile" ]; then
          {
            printf '\n# Added by the ntsx installer\n'
            # shellcheck disable=SC2016 # literal $HOME/$PATH for the generated profile
            printf 'export PATH="$HOME/.local/bin:$PATH"\n'
          } >> "$profile" 2>/dev/null || die "could not update $profile"
          info "added $PREFIX to PATH in $profile"
          info "open a new shell or run: . \"$profile\""
        fi
      fi
    fi
    ;;
esac

info "run 'ntsx --version' to verify the installation"
