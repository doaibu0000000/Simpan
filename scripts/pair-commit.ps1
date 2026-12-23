<#
.SYNOPSIS
    Membuat git commit dengan trailer Co-authored-by otomatis dari .pair-config.json.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\scripts\pair-commit.ps1 -Message "feat(core): define domain models"
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$Message,

    [string]$Body = ""
)

$ErrorActionPreference = "Stop"

$repoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$configPath = Join-Path $repoRoot ".pair-config.json"

if (-not (Test-Path $configPath)) {
    Write-Error "File .pair-config.json belum ada! Salin .pair-config.example.json menjadi .pair-config.json lalu isi nama & email GitHub temanmu."
    exit 1
}

$config = Get-Content $configPath -Raw | ConvertFrom-Json
if ([string]::IsNullOrWhiteSpace($config.coAuthorName) -or [string]::IsNullOrWhiteSpace($config.coAuthorEmail)) {
    Write-Error "coAuthorName dan coAuthorEmail di .pair-config.json tidak boleh kosong."
    exit 1
}

if ($config.coAuthorEmail -like "*username-teman*") {
    Write-Error "Email di .pair-config.json masih berupa contoh! Ganti dengan email GitHub temanmu yang asli."
    exit 1
}

$staged = git diff --cached --name-only
if (-not $staged) {
    Write-Error "Belum ada perubahan yang di-stage. Jalankan 'git add .' terlebih dahulu."
    exit 1
}

$trailer = "Co-authored-by: $($config.coAuthorName) <$($config.coAuthorEmail)>"

Write-Host ""
Write-Host "=== Preview Commit ===" -ForegroundColor Cyan
Write-Host $Message
if (-not [string]::IsNullOrWhiteSpace($Body)) {
    Write-Host ""
    Write-Host $Body
}
Write-Host ""
Write-Host $trailer -ForegroundColor Green
Write-Host "======================" -ForegroundColor Cyan
Write-Host ""

if ([string]::IsNullOrWhiteSpace($Body)) {
    git commit -m $Message -m $trailer
} else {
    git commit -m $Message -m $Body -m $trailer
}

if ($LASTEXITCODE -eq 0) {
    Write-Host "Commit co-authored berhasil dibuat!" -ForegroundColor Green
}
