#!/bin/bash
set -euo pipefail
# PRの概要を取得（リポジトリとPRの番号は、返信などの手順でも使う）
# shellcheck source=common.sh
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
resolve_pr "${1:-}"

gh api "repos/$REPO/pulls/$PR_NUM" --jq '{
  repo: .base.repo.full_name,
  number,
  title,
  url: .html_url,
  headRefName: .head.ref,
  baseRefName: .base.ref,
  state,
  merged
}'
