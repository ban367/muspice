#!/bin/bash
set -euo pipefail
# レビューのスレッドを取得（ページング対応）
# shellcheck source=common.sh
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
resolve_pr "${1:-}"

# resolveしたかは、GraphQLでしか分からない。GraphQLを使えない時（クラウドのセッション）は、
# RESTのコメントをスレッドにまとめて返す（`"source": "rest"`。`isResolved`はnull）
QUERY='query($owner:String!,$repo:String!,$pr:Int!,$after:String){repository(owner:$owner,name:$repo){pullRequest(number:$pr){reviewThreads(first:100,after:$after){pageInfo{hasNextPage,endCursor}nodes{id,isResolved,isOutdated,comments(first:1){nodes{databaseId,body,author{login},path,line}}}}}}}'

fetch_with_graphql() {
  local after="null" has_next="true" nodes='[]' response
  while [ "$has_next" = "true" ]; do
    response=$(gh api graphql -f query="$QUERY" \
      -F owner="${REPO%%/*}" -F repo="${REPO##*/}" -F pr="$PR_NUM" -F after="$after" 2>/dev/null) || return 1
    nodes=$(printf '%s\n' "$response" |
      jq --argjson nodes "$nodes" '$nodes + .data.repository.pullRequest.reviewThreads.nodes') || return 1
    has_next=$(printf '%s\n' "$response" | jq -r '.data.repository.pullRequest.reviewThreads.pageInfo.hasNextPage')
    after=$(printf '%s\n' "$response" | jq -r '.data.repository.pullRequest.reviewThreads.pageInfo.endCursor')
  done
  printf '%s\n' "$nodes" | jq '{source: "graphql", threads: [.[] | {
    id, isResolved, isOutdated,
    commentId: .comments.nodes[0].databaseId,
    author: .comments.nodes[0].author.login,
    path: .comments.nodes[0].path,
    line: .comments.nodes[0].line,
    body: .comments.nodes[0].body
  }]}'
}

fetch_with_rest() {
  gh api --paginate "repos/$REPO/pulls/$PR_NUM/comments" | jq -s '
    add // [] | group_by(.in_reply_to_id // .id) | {source: "rest", threads: [.[] | sort_by(.created_at) | {
      id: null, isResolved: null, isOutdated: (.[0].line == null and .[0].subject_type != "file"),
      commentId: .[0].id,
      author: .[0].user.login,
      path: .[0].path,
      line: .[0].line,
      body: .[0].body,
      replies: [.[1:][] | {author: .user.login, createdAt: .created_at, body}]
    }]}'
}

fetch_with_graphql || fetch_with_rest
