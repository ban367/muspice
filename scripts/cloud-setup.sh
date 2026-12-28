#!/bin/bash
# クラウド環境（Claude Codeのクラウドセッション。Ubuntu 24.04）に、開発に要るものを入れる（ADR-175）
#
# 使い方は2つ:
# - 環境の設定の「Setup script」に、このファイルの中身を貼る（結果は、環境のキャッシュに残る）
# - セッションの中で、リポジトリの直下から`bash scripts/cloud-setup.sh`を流す（版が変わった時・
#   入っていない時）。入っているものは、入れ直さない
#
# 入れるもの:
# - Tauri・再生エンジンのビルドに要るシステムのパッケージ（`.github/workflows/ci.yml`と同じもの）
# - `.node-version`のNode.js（`/opt/muspice-node`。`PATH`の通った場所にもリンクを置く）
# - `rust-toolchain.toml`のRust（rustupがなければ、rustupも）
#
# `node_modules`は入れない（リポジトリの直下で`npm ci`を流す）。

set -uo pipefail

RAW_BASE='https://raw.githubusercontent.com/ban367/muspice/main'
NODE_LINK='/opt/muspice-node'
export DEBIAN_FRONTEND=noninteractive

if [[ "$(uname -s)" != 'Linux' || "$(id -u)" != '0' ]]; then
  echo 'error: this script is only for the cloud environment (root on Ubuntu)' >&2
  exit 1
fi

# リポジトリの中から流した時は、その場所（貼り付けて使う時は、リポジトリがあるとは限らないため、空）
repo_root=''
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]:-/nonexistent/x}")" 2>/dev/null && pwd)"
if [[ -n "$script_dir" && -f "$script_dir/../src-tauri/tauri.conf.json" ]]; then
  repo_root="$(cd "$script_dir/.." && pwd)"
fi

download() {
  curl --fail --silent --show-error --location --retry 3 --output "$2" "$1"
}

# 版を書いたファイルを読む（リポジトリの中にいなければ、mainのものを取ってくる）
read_version_file() {
  if [[ -n "$repo_root" ]]; then
    cat "$repo_root/$1"
  else
    curl --fail --silent --show-error --location --retry 3 "$RAW_BASE/$1"
  fi
}

install_packages() {
  # 使わないリポジトリ（PPAなど）の更新に失敗しても、Ubuntuのパッケージは入れられる
  apt-get update -qq || echo 'warning: apt-get update reported errors' >&2
  # fonts-noto-cjk: `dev:mock`の画面を撮る時に、日本語が豆腐にならないようにする
  # force-unsafe-io: 使い捨てのVMのため、1ファイルごとのディスクへの書き込みを待たずに、速く入れる
  apt-get install -y -qq --no-install-recommends -o Dpkg::Options::=--force-unsafe-io \
    build-essential ca-certificates cmake curl git jq pkg-config \
    libwebkit2gtk-4.1-dev librsvg2-dev patchelf libgtk-3-dev \
    libayatana-appindicator3-dev libasound2-dev \
    fonts-noto-cjk >/dev/null
}

install_node() {
  local version arch name work
  version="$(read_version_file .node-version | tr -d '[:space:]')"
  version="${version#v}"
  if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "error: unexpected Node.js version: '$version'" >&2
    return 1
  fi
  case "$(uname -m)" in
    x86_64) arch='x64' ;;
    aarch64) arch='arm64' ;;
    *)
      echo "error: unsupported architecture: $(uname -m)" >&2
      return 1
      ;;
  esac

  name="node-v$version-linux-$arch"
  if [[ ! -x "/opt/$name/bin/node" ]]; then
    work="$(mktemp -d)"
    download "https://nodejs.org/dist/v$version/$name.tar.gz" "$work/$name.tar.gz" &&
      download "https://nodejs.org/dist/v$version/SHASUMS256.txt" "$work/SHASUMS256.txt" &&
      (cd "$work" && grep " $name.tar.gz\$" SHASUMS256.txt | sha256sum --check --status) &&
      tar -xzf "$work/$name.tar.gz" -C /opt --no-same-owner
    local status=$?
    rm -rf "$work"
    if [[ $status -ne 0 ]]; then
      echo "error: could not install Node.js $version" >&2
      return 1
    fi
  fi

  ln -sfn "/opt/$name" "$NODE_LINK"
  # クラウドの`PATH`は、`/root/.local/bin`・`/opt/node22/bin`（初めから入っているNode.js 22）・
  # `/usr/local/bin`の順。`/usr/local/bin`だけでは、22が先に使われる
  mkdir -p /root/.local/bin
  for command in node npm npx; do
    ln -sf "$NODE_LINK/bin/$command" "/root/.local/bin/$command"
    ln -sf "$NODE_LINK/bin/$command" "/usr/local/bin/$command"
  done
}

install_rust() {
  local channel arch work
  channel="$(read_version_file rust-toolchain.toml | sed -n 's/^channel *= *"\([0-9A-Za-z.-]*\)".*/\1/p')"
  if [[ -z "$channel" ]]; then
    echo 'error: could not read the Rust version' >&2
    return 1
  fi

  export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
  if ! command -v rustup >/dev/null; then
    arch="$(uname -m)-unknown-linux-gnu"
    work="$(mktemp -d)"
    download "https://static.rust-lang.org/rustup/dist/$arch/rustup-init" "$work/rustup-init" &&
      download "https://static.rust-lang.org/rustup/dist/$arch/rustup-init.sha256" "$work/sha256" &&
      echo "$(cut -d' ' -f1 "$work/sha256")  $work/rustup-init" | sha256sum --check --status &&
      chmod +x "$work/rustup-init" &&
      "$work/rustup-init" -y --quiet --no-modify-path --profile minimal --default-toolchain none
    local status=$?
    rm -rf "$work"
    if [[ $status -ne 0 ]]; then
      echo 'error: could not install rustup' >&2
      return 1
    fi
    # rustupを通さないcargoが先に入っていても、`rust-toolchain.toml`の版を使うようにする
    for command in rustup cargo rustc rustfmt cargo-fmt cargo-clippy clippy-driver rustdoc; do
      ln -sf "${CARGO_HOME:-$HOME/.cargo}/bin/$command" "/usr/local/bin/$command"
    done
  fi

  rustup toolchain install "$channel" --profile minimal --component clippy --component rustfmt
}

# 5分ほどを超えると、環境のキャッシュに残らないため、同時に進める。1つが失敗しても、残りは続ける
# （フロントエンドだけの作業には、Rustやパッケージが要らない）
steps=(install_packages install_node install_rust)
logs="$(mktemp -d)"
pids=()
for step in "${steps[@]}"; do
  ("$step" && echo "done (${SECONDS}s)") >"$logs/$step" 2>&1 &
  pids+=($!)
done

failed=()
for i in "${!steps[@]}"; do
  wait "${pids[$i]}" || failed+=("${steps[$i]}")
  echo "==> ${steps[$i]}"
  tail -n 20 "$logs/${steps[$i]}"
done
rm -rf "$logs"

if [[ ${#failed[@]} -eq 0 ]]; then
  echo "All steps finished in ${SECONDS}s"
  exit 0
fi

echo "warning: failed steps: ${failed[*]}" >&2
# 環境の設定から流す時は、失敗で終わるとセッションが始まらないことがあるため、成功で終わる
# （セッションの中で流し直せる）。リポジトリの中から流した時は、失敗を終了コードで知らせる
[[ -z "$repo_root" ]]
