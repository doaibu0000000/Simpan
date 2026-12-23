<#
.SYNOPSIS
    Membuat branch baru dari main untuk memulai PR berikutnya dari ROADMAP_48_PR.md.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\scripts\new-pr.ps1 -Branch "feat/pr-01-domain-models"
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$Branch
)

$ErrorActionPreference = "Stop"

$status = git status --porcelain
if ($status) {
    Write-Error "Working tree masih memiliki perubahan yang belum di-commit. Commit atau stash terlebih dahulu."
    exit 1
}

git checkout main
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$hasOrigin = git remote | Select-String -Pattern "^origin$"
if ($hasOrigin) {
    Write-Host "Menarik update terbaru dari origin/main..." -ForegroundColor Cyan
    git pull --ff-only origin main
}

git checkout -b $Branch
if ($LASTEXITCODE -eq 0) {
    Write-Host "Branch '$Branch' siap! Setelah coding, stage lalu commit dengan .\scripts\pair-commit.ps1" -ForegroundColor Green
}
