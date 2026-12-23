#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "Penggunaan: ./scripts/new-pr.sh feat/pr-01-domain-models"
  exit 1
fi

BRANCH="$1"

if [ -n "$(git status --porcelain)" ]; then
  echo "Error: Working tree masih kotor. Commit atau stash perubahan terlebih dahulu."
  exit 1
fi

git checkout main
if git remote | grep -qx "origin"; then
  echo "Menarik update terbaru dari origin/main..."
  git pull --ff-only origin main
fi

git checkout -b "$BRANCH"
echo "Branch '$BRANCH' siap! Setelah coding, gunakan ./scripts/pair-commit.sh untuk commit."
