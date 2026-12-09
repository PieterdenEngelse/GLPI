# Build the glpi-inv MSI with WiX v5 - on Windows, because of the setup
# wizard (wixl, which builds on Linux, cannot make dialogs).
#
#   scripts\build-msi.ps1 [-Version 0.1.0] [-Out dist\out]
#
# Needs, from the Linux side (`just dist-windows` on NixOS stages both):
#   dist\stage\windows\glpi-inv.exe   the Windows binary
#   dist\gen\wix-files.wxs            the files, from dist/files.toml (tools/dist-gen)
# and here: the .NET SDK (8 or newer). WiX itself is installed on first use
# as a dotnet global tool, pinned to 5.0.2, with the UI and Util extensions.
#
# Writes dist\out\glpi-inv-<version>-x64.msi and its .sha256.
param(
    [string] $Version = '',
    [string] $Out = 'dist\out'
)
$ErrorActionPreference = 'Stop'
$WixVersion = '5.0.2'
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

if (-not $Version) {
    $Version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"$' | Select-Object -First 1).Matches[0].Groups[1].Value
}
foreach ($f in 'dist\stage\windows\glpi-inv.exe', 'dist\gen\wix-files.wxs') {
    if (-not (Test-Path $f)) { throw "$f is missing - run ``just dist-windows`` (NixOS) and copy dist\stage and dist\gen here" }
}

# --- WiX v5, pinned. v6 and later require accepting the OSMF EULA.
$wix = Get-Command wix -ErrorAction SilentlyContinue
$have = if ($wix) { (& wix --version) -replace '\+.*$', '' } else { '' }
if ($have -ne $WixVersion) {
    # nuget.org named explicitly: a fresh .NET SDK may have no feed configured
    $feed = @('--add-source', 'https://api.nuget.org/v3/index.json')
    if ($have) { & dotnet tool update --global wix --version $WixVersion @feed } else { & dotnet tool install --global wix --version $WixVersion @feed }
    if ($LASTEXITCODE -ne 0) { throw 'installing WiX failed' }
    $env:PATH += ";$env:USERPROFILE\.dotnet\tools"
}
$exts = & wix extension list --global
foreach ($e in 'WixToolset.UI.wixext', 'WixToolset.Util.wixext') {
    if (-not ($exts -match "^$([regex]::Escape($e)) $([regex]::Escape($WixVersion))")) {
        # `wix extension add` reads only NuGet config files: give it one naming
        # nuget.org, in a scratch folder, rather than changing the user's.
        $cfg = Join-Path $env:TEMP "glpi-inv-nuget-$PID"
        New-Item -ItemType Directory -Force $cfg | Out-Null
        Set-Content -Path (Join-Path $cfg 'nuget.config') -Encoding UTF8 -Value @'
<?xml version="1.0" encoding="utf-8"?>
<configuration><packageSources><add key="nuget.org" value="https://api.nuget.org/v3/index.json" /></packageSources></configuration>
'@
        Push-Location $cfg
        try { & wix extension add --global "$e/$WixVersion" } finally { Pop-Location; Remove-Item -Recurse -Force $cfg }
        if ($LASTEXITCODE -ne 0) { throw "adding $e failed" }
    }
}

# --- the generated fragment is WiX v3 (wixl's dialect); convert a copy.
$gen = Join-Path $env:TEMP "glpi-inv-wix-$PID"
New-Item -ItemType Directory -Force $gen | Out-Null
try {
    $files = Join-Path $gen 'wix-files.wxs'
    Copy-Item dist\gen\wix-files.wxs $files
    # It reports each change on stderr and exits non-zero when it changed
    # something - both expected; Windows PowerShell would throw on the stderr.
    $ErrorActionPreference = 'Continue'
    & wix convert $files 2>&1 | Out-Null
    $ErrorActionPreference = 'Stop'
    if (-not (Select-String -Path $files -Pattern 'wixtoolset.org/schemas/v4/wxs' -Quiet)) { throw "wix convert did not convert $files" }

    New-Item -ItemType Directory -Force $Out | Out-Null
    $msi = Join-Path $Out "glpi-inv-$Version-x64.msi"
    # Sources resolve against the repo root (dist/stage/..., README.md) and
    # dist\windows (glpi-server\..., GLPI.url, license.rtf).
    & wix build -arch x64 -d "Version=$Version" `
        -ext WixToolset.UI.wixext -ext WixToolset.Util.wixext `
        -bindpath $Root -bindpath (Join-Path $Root 'dist\windows') `
        -o $msi dist\windows\glpi-inv.wxs dist\windows\glpi-inv-ui.wxs $files
    if ($LASTEXITCODE -ne 0) { throw 'wix build failed' }
    Remove-Item (Join-Path $Out "glpi-inv-$Version-x64.wixpdb") -ErrorAction SilentlyContinue

    $h = (Get-FileHash -Algorithm SHA256 $msi).Hash.ToLower()
    Set-Content -Path "$msi.sha256" -Value "$h  $(Split-Path -Leaf $msi)" -Encoding ASCII
    Get-Item $msi | Select-Object FullName, Length
} finally {
    Remove-Item -Recurse -Force $gen -ErrorAction SilentlyContinue
}
