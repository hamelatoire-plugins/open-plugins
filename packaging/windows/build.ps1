# Builds $PLUGIN_TARGET\installer\<repo>-<version>-windows-setup.exe from the bundles in
# $PLUGIN_TARGET\bundled. scripts/plugin_installers.py runs it and sets the PLUGIN_* values.
$ErrorActionPreference = 'Stop'
$name = $env:PLUGIN_NAME
$bundled = "$env:PLUGIN_TARGET\bundled"

foreach ($bundle in "$name.vst3", "$name.clap") {
    if (-not (Test-Path "$bundled\$bundle")) {
        throw "$bundled\$bundle is missing. Run: cargo xtask bundle $env:PLUGIN_CRATE --release"
    }
}

# iscc is on PATH after `choco install innosetup`. A winget or manual install leaves it in
# Inno Setup's own folder.
$iscc = (Get-Command iscc -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) { throw 'Inno Setup not found. Install it with: choco install innosetup' }

Write-Host "Building the installer for $name $env:PLUGIN_VERSION"
& $iscc "/DBundleName=$name" "/DAppVersion=$env:PLUGIN_VERSION" "/DBundleDir=$bundled" `
    "/DPluginRoot=$env:PLUGIN_ROOT" "/DRepo=$env:PLUGIN_REPO" "/DTitle=$env:PLUGIN_TITLE" `
    "/DAppGuid=$env:PLUGIN_WINDOWS_APP_ID" "/O$env:PLUGIN_TARGET\installer" "$PSScriptRoot\installer.iss"
if ($LASTEXITCODE -ne 0) { throw "iscc failed with exit code $LASTEXITCODE" }
