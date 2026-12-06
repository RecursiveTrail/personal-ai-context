# Install the latest Paiku Windows build from GitHub Releases (NSIS).
#
# Usage (PowerShell):
#   irm https://raw.githubusercontent.com/RecursiveTrail/personal-ai-context/main/scripts/install-paiku.ps1 | iex
#
# Optional:
#   $env:PAIKU_VERSION = '0.2.2'
#   $env:PAIKU_REPO = 'owner/repo'

$ErrorActionPreference = 'Stop'

$Repo = if ($env:PAIKU_REPO) { $env:PAIKU_REPO } else { 'RecursiveTrail/personal-ai-context' }
$Ua = 'paiku-install-script'

if (-not [Environment]::Is64BitOperatingSystem) {
  throw 'error: this installer only supports 64-bit Windows'
}

$apiUrl = "https://api.github.com/repos/$Repo/releases/latest"
if ($env:PAIKU_VERSION) {
  $tag = $env:PAIKU_VERSION.TrimStart('v', 'V')
  $apiUrl = "https://api.github.com/repos/$Repo/releases/tags/$tag"
}

$headers = @{
  Accept = 'application/vnd.github+json'
  'User-Agent' = $Ua
}

Write-Host "Fetching release metadata for $Repo…"
try {
  $release = Invoke-RestMethod -Uri $apiUrl -Headers $headers
} catch {
  if ($env:PAIKU_VERSION) {
    $alt = "https://api.github.com/repos/$Repo/releases/tags/v$($env:PAIKU_VERSION.TrimStart('v','V'))"
    $release = Invoke-RestMethod -Uri $alt -Headers $headers
  } else {
    throw
  }
}

$asset = $release.assets |
  Where-Object { $_.name -match '(?i)x64-setup\.exe$' } |
  Select-Object -First 1

if (-not $asset) {
  throw 'error: no Windows x64 NSIS setup.exe in that release yet'
}

$tagName = $release.tag_name
$destDir = Join-Path $env:LOCALAPPDATA 'Paiku'
$setupPath = Join-Path $env:TEMP $asset.name

Write-Host "Installing Paiku $tagName ($($asset.name)) → $destDir"
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $setupPath -Headers @{ 'User-Agent' = $Ua }

# Tauri NSIS: /S silent only (no /R); launch Paiku.exe ourselves after install
# (currentUser install dir → %LOCALAPPDATA%\Paiku)
$proc = Start-Process -FilePath $setupPath -ArgumentList '/S' -Wait -PassThru
if ($proc.ExitCode -ne 0 -and $null -ne $proc.ExitCode) {
  throw "error: NSIS installer exited with code $($proc.ExitCode)"
}

$exe = Join-Path $destDir 'Paiku.exe'
if (Test-Path $exe) {
  Start-Process $exe
} else {
  Write-Host "Installed. If Paiku did not open, launch from Start Menu or $destDir"
}

Write-Host "Done. If SmartScreen blocks the app: More info → Run anyway."
