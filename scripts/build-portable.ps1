param(
  [string]$Version = "",
  [string]$Tag = ""
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$pkg = Get-Content -Raw -Path (Join-Path $root 'package.json') | ConvertFrom-Json
if (-not $Version) { $Version = $pkg.version }
if (-not $Tag) { $Tag = $Version }

$exePath = Join-Path $root 'src-tauri\target\release\kickflip.exe'
if (-not (Test-Path $exePath)) {
  throw "No se encontró el binario release en $exePath"
}

$outDir = Join-Path $root 'release-artifacts'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$staging = Join-Path $outDir 'portable-staging'
if (Test-Path $staging) { Remove-Item -Recurse -Force $staging }
New-Item -ItemType Directory -Force -Path $staging | Out-Null

Copy-Item $exePath -Destination (Join-Path $staging 'KickFlip.exe')
Copy-Item (Join-Path $root 'overlays') -Destination (Join-Path $staging 'overlays') -Recurse
Copy-Item (Join-Path $root 'LICENSE') -Destination (Join-Path $staging 'LICENSE')
Set-Content -Path (Join-Path $staging 'portable.flag') -Value "portable=true" -Encoding Ascii

$portableZip = Join-Path $outDir "KickFlip_${Version}_x64-portable.zip"
if (Test-Path $portableZip) { Remove-Item -Force $portableZip }
Compress-Archive -Path "$staging\*" -DestinationPath $portableZip -CompressionLevel Optimal
Remove-Item -Recurse -Force $staging

$nsisDir = Join-Path $root 'src-tauri\target\release\bundle\nsis'
$exactExe = Join-Path $nsisDir "KickFlip_${Version}_x64-setup.exe"
$setupExe = if (Test-Path $exactExe) {
  Get-Item $exactExe
} else {
  Get-ChildItem -Path $nsisDir -File |
    Where-Object { $_.Name -like '*_x64-setup.exe' -and (Test-Path "$($_.FullName).sig") } |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
}
$sigFile = if ($setupExe) { "$($setupExe.FullName).sig" } else { $null }

if ($setupExe -and $sigFile -and (Test-Path $sigFile)) {
  Copy-Item $setupExe.FullName -Destination (Join-Path $outDir $setupExe.Name) -Force
  Copy-Item $sigFile -Destination (Join-Path $outDir "$($setupExe.Name).sig") -Force

  $sigContent = (Get-Content -Raw -Path $sigFile).Trim()
  $manifest = [ordered]@{
    version = $Version
    notes = "KickFlip $Version"
    pub_date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = [ordered]@{
      "windows-x86_64" = [ordered]@{
        signature = $sigContent
        url = "https://github.com/alvaro-salort/KickFlip/releases/download/$Tag/$($setupExe.Name)"
      }
    }
  }
  $latestJsonPath = Join-Path $outDir 'latest.json'
  $jsonText = ($manifest | ConvertTo-Json -Depth 5) + "`n"
  [System.IO.File]::WriteAllText($latestJsonPath, $jsonText, [System.Text.UTF8Encoding]::new($false))
  Write-Output "Generado: $latestJsonPath"
} else {
  Write-Warning "No se encontró instalador firmado (.sig) en $nsisDir"
}

Write-Output "Generado: $portableZip"
