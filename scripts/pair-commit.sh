#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "Penggunaan: ./scripts/pair-commit.sh \"feat(core): pesan commit\" [\"body opsional\"]"
  exit 1
fi

MESSAGE="$1"
BODY="${2:-}"
REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CONFIG_PATH="$REPO_ROOT/.pair-config.json"

if [ ! -f "$CONFIG_PATH" ]; then
  echo "Error: .pair-config.json belum ada! Salin .pair-config.example.json menjadi .pair-config.json terlebih dahulu."
  exit 1
fi

CO_NAME=$(node -e "const c = require(process.argv[1]); console.log(c.coAuthorName || '');" "$CONFIG_PATH")
CO_EMAIL=$(node -e "const c = require(process.argv[1]); console.log(c.coAuthorEmail || '');" "$CONFIG_PATH")

if [ -z "$CO_NAME" ] || [ -z "$CO_EMAIL" ]; then
  echo "Error: coAuthorName dan coAuthorEmail di .pair-config.json harus diisi."
  exit 1
fi

if [[ "$CO_EMAIL" == *"username-teman"* ]]; then
  echo "Error: Ganti email contoh di .pair-config.json dengan email GitHub temanmu yang asli."
  exit 1
fi

if [ -z "$(git diff --cached --name-only)" ]; then
  echo "Error: Belum ada file yang di-stage. Jalankan 'git add .' terlebih dahulu."
  exit 1
fi

TRAILER="Co-authored-by: ${CO_NAME} <${CO_EMAIL}>"

echo ""
echo "=== Preview Commit ==="
echo "$MESSAGE"
[ -n "$BODY" ] && printf "\n%s\n" "$BODY"
printf "\n%s\n" "$TRAILER"
echo "======================"
echo ""

if [ -z "$BODY" ]; then
  git commit -m "$MESSAGE" -m "$TRAILER"
else
  git commit -m "$MESSAGE" -m "$BODY" -m "$TRAILER"
fi
