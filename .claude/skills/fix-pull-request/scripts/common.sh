#!/bin/bash
# リポジトリとPRを決める（ほかのスクリプトから`source`で読み込む）
#
# REST APIだけを使う。Claude Codeのクラウドセッションでは、GraphQLを使えず、GraphQLを使う
# `gh pr`・`gh issue`・`gh repo view`も403になるため（手元でも同じスクリプトを使う）

# URLから`所有者/リポジトリ`を取り出す
# （クラウドではプロキシのURLになるため、ホストは見ずに、終わりの2つだけを読む）
repo_from_url() {
  local url="${1%/}"
  url="${url%.git}"
  [[ "$url" =~ [/:]([A-Za-z0-9._-]+/[A-Za-z0-9._-]+)$ ]] || return 1
  printf '%s\n' "${BASH_REMATCH[1]}"
}

# originのURLから`所有者/リポジトリ`を決め、REPOに入れる
resolve_repo() {
  REPO=$(repo_from_url "$(git remote get-url origin)") || {
    echo "エラー: originのURLからリポジトリを決められませんでした。" >&2
    return 1
  }
}

# PRの番号を決め、PR_NUMに入れる
# 引数は、番号・PRのURL・ブランチ名（`所有者:ブランチ名`も可）のどれか（省いた時は、今のブランチ）
resolve_pr() {
  local arg="${1:-}"
  resolve_repo || return 1
  if [[ "$arg" =~ ^[0-9]+$ ]]; then
    PR_NUM="$arg"
    return 0
  fi
  if [[ "$arg" =~ /pull/([0-9]+) ]]; then
    PR_NUM="${BASH_REMATCH[1]}"
    return 0
  fi

  local owner="${REPO%%/*}" branch="$arg"
  if [[ "$arg" == *:* ]]; then
    owner="${arg%%:*}"
    branch="${arg#*:}"
  elif [[ -z "$arg" ]]; then
    # フォークからのPRは、headの所有者が、このリポジトリの所有者と違う。`gh pr checkout`が
    # ブランチの設定に残す、フォークのURL（か、PRの番号）から決める
    local remote merge fork
    branch=$(git rev-parse --abbrev-ref HEAD)
    remote=$(git config "branch.$branch.pushRemote" || git config "branch.$branch.remote" || true)
    merge=$(git config "branch.$branch.merge" || true)
    if [[ "$merge" =~ ^refs/pull/([0-9]+)/head$ ]]; then
      PR_NUM="${BASH_REMATCH[1]}"
      return 0
    fi
    fork=$(repo_from_url "$(git remote get-url "$remote" 2>/dev/null || printf '%s' "$remote")" || true)
    # 所有者が同じ時は、追跡先の名前を使わない（`origin/main`から作ったブランチは、mainを追跡する）
    if [[ -n "$fork" && "${fork%%/*}" != "$owner" ]]; then
      owner="${fork%%/*}"
      branch="${merge#refs/heads/}"
    fi
  fi

  # 開いているPRを優先し、なければ、最も新しいもの
  PR_NUM=$(gh api -X GET "repos/$REPO/pulls" -f state=all -f head="$owner:$branch" \
    --jq '([.[] | select(.state == "open")] + .)[0].number // empty') || return 1
  [[ -n "$PR_NUM" ]] && return 0

  # 所有者が分からないフォークのPR: 開いているPRから、headのブランチ名が同じものを探す
  if [[ "$arg" != *:* ]]; then
    local found
    found=$(BRANCH="$branch" gh api --paginate "repos/$REPO/pulls?state=open&per_page=100" \
      --jq '.[] | select(.head.ref == env.BRANCH) | "\(.number) \(.head.label)"') || return 1
    if [[ "$found" == *$'\n'* ]]; then
      echo "エラー: ブランチ名 '$branch' のプルリクエストが複数あります。番号で指定してください。" >&2
      printf '%s\n' "$found" >&2
      return 1
    fi
    PR_NUM="${found%% *}"
  fi
  if [[ -z "$PR_NUM" ]]; then
    echo "エラー: ブランチ '$branch' のプルリクエストが見つかりませんでした。" >&2
    return 1
  fi
}
