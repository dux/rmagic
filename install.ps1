# Installs (or upgrades to) the latest rmagic release for Windows x64:
#   irm https://github.com/dux/rmagic/releases/latest/download/install.ps1 | iex
# RMAGIC_INSTALL_DIR  where rmagic.exe and its libvips DLLs go (default %LOCALAPPDATA%\rmagic)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

if (-not [Environment]::Is64BitOperatingSystem) { throw 'rmagic: only 64-bit Windows has a prebuilt binary' }

$base = 'https://github.com/dux/rmagic/releases/latest/download'
$file = 'rmagic-x86_64-pc-windows-msvc.zip'
$dir = if ($env:RMAGIC_INSTALL_DIR) { $env:RMAGIC_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'rmagic' }
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("rmagic-" + [guid]::NewGuid())
New-Item -ItemType Directory $tmp | Out-Null
try {
  Write-Host "rmagic: downloading $file"
  Invoke-WebRequest "$base/$file" -OutFile "$tmp\$file" -UseBasicParsing
  Invoke-WebRequest "$base/$file.sha256" -OutFile "$tmp\$file.sha256" -UseBasicParsing
  $want = ((Get-Content "$tmp\$file.sha256" -Raw).Trim() -split '\s+')[0]
  $got = (Get-FileHash "$tmp\$file" -Algorithm SHA256).Hash.ToLower()
  if ($want -ne $got) { throw "rmagic: checksum mismatch for $file" }
  Expand-Archive "$tmp\$file" -DestinationPath "$tmp\pkg"
  New-Item -ItemType Directory -Force $dir | Out-Null
  Copy-Item "$tmp\pkg\*" $dir -Recurse -Force
} finally {
  Remove-Item $tmp -Recurse -Force
}

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if ((("$userPath" -split ';') -notcontains $dir)) {
  [Environment]::SetEnvironmentVariable('Path', (("$userPath".TrimEnd(';') + ";$dir").TrimStart(';')), 'User')
  $env:Path += ";$dir"
  Write-Host "rmagic: added $dir to your PATH (new terminals pick it up)"
}

# libvips' Windows build has no HEVC decoder, so doctor reports HEIC missing there
& "$dir\rmagic.exe" doctor
Write-Host "rmagic: installed $dir\rmagic.exe"
