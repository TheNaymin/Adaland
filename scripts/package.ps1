# Builds the release and makes the files of a release in dist\:
#   Adaland-<version>-portable.zip   always
#   Adaland-Setup-<version>.exe      when Inno Setup 6 (ISCC.exe) is installed
# Stop a running Adaland first: the build replaces target\release\adaland.exe.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
# SHA256SUMS lists every file in dist: remove the files of older releases.
Get-ChildItem $dist -File |
    Where-Object { $_.Name -like 'Adaland-*-portable.zip' -or $_.Name -like 'Adaland-Setup-*.exe' -or $_.Name -eq 'SHA256SUMS.txt' } |
    Remove-Item -Force

# Keep the paths of the build machine out of the exe. The 0x1f separator allows spaces in paths.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
$flags = @()
if ($oldFlags) { $flags = $oldFlags -split [char]0x1f }
elseif ($env:RUSTFLAGS) { $flags = -split $env:RUSTFLAGS }
$flags += "--remap-path-prefix=$cargoHome=/cargo", "--remap-path-prefix=$root=/adaland"
try {
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
}
$exe = Join-Path $root 'target\release\adaland.exe'
if ((Get-Item $exe).VersionInfo.ProductVersion -ne $version) { throw 'adaland.exe has no version resource: is windres on the PATH?' }

# Fail if the user folder is still in the exe. UTF-16 text can start at an odd offset.
$bytes = [IO.File]::ReadAllBytes($exe)
$texts = @(
    [Text.Encoding]::UTF8.GetString($bytes),
    [Text.Encoding]::Unicode.GetString($bytes),
    [Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1)
)
foreach ($needle in $env:USERPROFILE, "Users\$env:USERNAME") {
    foreach ($text in $texts) {
        if ($text.IndexOf($needle, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw 'adaland.exe contains the path of the user folder' }
    }
}

# Portable: the mark file keeps settings and records in .\data next to the program.
$stage = Join-Path $root "target\package\Adaland-$version"
Remove-Item -Recurse -Force (Split-Path $stage) -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $exe $stage
Set-Content (Join-Path $stage 'portable') 'This file makes Adaland portable. Settings and records stay in the data folder.'
Copy-Item README.md, README.tr.md, CHANGELOG.md, LICENSE $stage
$zip = Join-Path $dist "Adaland-$version-portable.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path $stage -DestinationPath $zip
Write-Host "portable:  $zip"

$iscc = @(
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source,
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) {
    Write-Warning 'Inno Setup 6 is not installed: no installer. winget install JRSoftware.InnoSetup'
    exit 0
}
& $iscc /Q "/DVersion=$version" "/DSource=$(Split-Path $exe)" (Join-Path $root 'installer\adaland.iss')
if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }
Write-Host "installer: $(Join-Path $dist "Adaland-Setup-$version.exe")"
$sums = Join-Path $dist 'SHA256SUMS.txt'
Remove-Item $sums -ErrorAction SilentlyContinue
$lines = Get-ChildItem $dist -File | Get-FileHash -Algorithm SHA256 | ForEach-Object { '{0}  {1}' -f $_.Hash.ToLower(), (Split-Path $_.Path -Leaf) } 
Set-Content $sums $lines
