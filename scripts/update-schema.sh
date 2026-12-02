#!/usr/bin/env bash
# Re-download Linear's public GraphQL schema.
set -euo pipefail
cd "$(dirname "$0")/.."
curl -fsSL https://raw.githubusercontent.com/linear/linear/master/packages/sdk/src/schema.graphql -o schema.graphql
echo "schema.graphql updated ($(wc -c < schema.graphql) bytes)"
