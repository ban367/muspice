#!/bin/bash
set -euo pipefail
# レビューのサマリー（APPROVED・CHANGES_REQUESTED・COMMENTEDと、本文）を取得
# shellcheck source=common.sh
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
resolve_pr "${1:-}"

gh api --paginate "repos/$REPO/pulls/$PR_NUM/reviews" \
  --jq '.[] | {id, author: .user.login, state, submittedAt: .submitted_at, body}'
