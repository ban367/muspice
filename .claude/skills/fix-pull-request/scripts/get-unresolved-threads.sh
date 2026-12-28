#!/bin/bash
set -euo pipefail
# レビューのスレッドを取得（ページング対応）
# shellcheck source=common.sh
source "$(dirname "${BASH_SOURCE[0]}")/common.sh"
resolve_pr "${1:-}"

# GraphQLを使えない時（クラウドのセッション）は、RESTのコメントをスレッドにまとめる。
# resolveしたかは、GitHubのRESTでは分からないため、クラウドのセッションだけにある経路（`ccr`）から
# 補う（`"source": "ccr"`）。それも使えなければ、`"source": "rest"`で、`isResolved`はnull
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
  local source="ccr" states
  # `[{"resolved": true, "comment_ids": [...], ...}]`が返る（GitHubそのものにはなく、404になる）
  states=$(gh api --paginate "repos/$REPO/pulls/$PR_NUM/ccr/review_threads" 2>/dev/null |
    jq -s 'add // [] | [.[] | .resolved as $r | .comment_ids[] | {key: tostring, value: $r}] | from_entries' 2>/dev/null) || {
    source="rest"
    states='{}'
  }
  gh api --paginate "repos/$REPO/pulls/$PR_NUM/comments" | jq -s --arg source "$source" --argjson states "$states" '
    add // [] | group_by(.in_reply_to_id // .id) | {source: $source, threads: [.[] | sort_by(.created_at) | {
      id: null, isResolved: $states[.[0].id | tostring],
      isOutdated: (.[0].line == null and .[0].subject_type != "file"),
      commentId: .[0].id,
      author: .[0].user.login,
      path: .[0].path,
      line: .[0].line,
      body: .[0].body,
      replies: [.[1:][] | {author: .user.login, createdAt: .created_at, body}]
    }]}'
}

fetch_with_graphql || fetch_with_rest
