#!/bin/bash
# リポジトリとPRを決める（ほかのスクリプトから`source`で読み込む）
#
# REST APIだけを使う。Claude Codeのクラウドセッションでは、GraphQLを使えず、GraphQLを使う
# `gh pr`・`gh issue`・`gh repo view`も403になるため（手元でも同じスクリプトを使う）

# originのURLから`所有者/リポジトリ`を決め、REPOに入れる
# （クラウドではプロキシのURLになるため、ホストは見ずに、終わりの2つだけを読む）
resolve_repo() {
  local url
  url=$(git remote get-url origin)
  url="${url%/}"
  url="${url%.git}"
  if [[ ! "$url" =~ [/:]([A-Za-z0-9._-]+/[A-Za-z0-9._-]+)$ ]]; then
    echo "エラー: originのURLからリポジトリを決められませんでした。" >&2
    return 1
  fi
  REPO="${BASH_REMATCH[1]}"
}

# PRの番号を決め、PR_NUMに入れる
# 引数は、番号・PRのURL・ブランチ名のどれか（省いた時は、今のブランチ）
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

  local branch="${arg:-$(git rev-parse --abbrev-ref HEAD)}"
  # 開いているPRを優先し、なければ、最も新しいもの
  PR_NUM=$(gh api -X GET "repos/$REPO/pulls" -f state=all -f head="${REPO%%/*}:$branch" \
    --jq '([.[] | select(.state == "open")] + .)[0].number // empty') || return 1
  if [[ -z "$PR_NUM" ]]; then
    echo "エラー: ブランチ '$branch' のプルリクエストが見つかりませんでした。" >&2
    return 1
  fi
}
