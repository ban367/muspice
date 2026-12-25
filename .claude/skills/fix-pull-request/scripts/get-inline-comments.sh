#!/bin/bash
set -euo pipefail
# インラインレビューコメント取得
# shellcheck source=common.sh
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
resolve_pr "${1:-}"

gh api --paginate "repos/$REPO/pulls/$PR_NUM/comments"
