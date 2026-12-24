# Builds the release exe and packs it into a Setup.exe in src-gpui\target\installer.
# Needs Inno Setup 6: winget install JRSoftware.InnoSetup
param(
    [string]$Iscc,
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$manifest = Join-Path $root 'src-gpui\Cargo.toml'

if (-not $Iscc) {
    $Iscc = @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Iscc) { throw 'Inno Setup 6 not found. Run: winget install JRSoftware.InnoSetup' }

$version = (Select-String -Path $manifest -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value

if (-not $SkipBuild) {
    # Link the C++ runtime into the exe so it also starts on PCs without the VC++ redistributable.
    $previousFlags = $env:RUSTFLAGS
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    try {
        cargo build --release --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    } finally {
        $env:RUSTFLAGS = $previousFlags
    }
}

& $Iscc /Q "/DAppVersion=$version" (Join-Path $PSScriptRoot 'moondrop-hub.iss')
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }
Get-Item (Join-Path $root "src-gpui\target\installer\MOONDROP-Hub-Desktop-$version-Setup.exe")
