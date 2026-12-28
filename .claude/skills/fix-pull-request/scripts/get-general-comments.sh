#!/bin/bash
set -euo pipefail
# 一般コメント取得
# shellcheck source=common.sh
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
resolve_pr "${1:-}"

gh api --paginate "repos/$REPO/issues/$PR_NUM/comments"
