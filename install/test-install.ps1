# Tests for install/install.ps1 against a local fixture (no network).
# Usage: pwsh -NoProfile -File install/test-install.ps1
$ErrorActionPreference = 'Stop'

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$installer = Join-Path $here 'install.ps1'
$work = Join-Path ([IO.Path]::GetTempPath()) ("mandor-install-test-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null

$failures = 0
function Ok([string]$Name) { Write-Host "PASS $Name" }
function Bad([string]$Name) { Write-Host "FAIL $Name"; $script:failures++ }

function New-File([string]$Path, [string]$Text) {
    $dir = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    [IO.File]::WriteAllText($Path, $Text)
}

function Invoke-Installer([string]$HomeDir, [string]$Dir, [string]$Version = '', [string]$Fixture = '') {
    $vars = @{
        HOME = $HomeDir
        MANDOR_INSTALL_DIR = $Dir
        MANDOR_NO_MODIFY_PATH = '1'
        NO_COLOR = '1'
        GITHUB_TOKEN = 'unused'
        MANDOR_INSTALL_FROM = $(if ($Fixture) { $Fixture } else { $script:fixture })
    }
    $old = @{}
    foreach ($k in $vars.Keys + 'MANDOR_VERSION') { $old[$k] = [Environment]::GetEnvironmentVariable($k, 'Process') }
    try {
        foreach ($k in $vars.Keys) { [Environment]::SetEnvironmentVariable($k, $vars[$k], 'Process') }
        [Environment]::SetEnvironmentVariable('MANDOR_VERSION', $(if ($Version) { $Version } else { $null }), 'Process')
        $shell = (Get-Process -Id $PID).Path
        & $shell -NoProfile -ExecutionPolicy Bypass -File $installer *> $null
        return $LASTEXITCODE
    } finally {
        foreach ($k in $old.Keys) { [Environment]::SetEnvironmentVariable($k, $old[$k], 'Process') }
    }
}

try {
    $fix = Join-Path $work 'fixture'
    $pkg = Join-Path $work 'pkg'
    New-Item -ItemType Directory -Path $fix, $pkg | Out-Null
    New-File (Join-Path $pkg 'mandor.exe') 'fixture-binary'
    $archive = 'mandor-cli-x86_64-pc-windows-msvc.zip'
    Compress-Archive -LiteralPath (Join-Path $pkg 'mandor.exe') -DestinationPath (Join-Path $work $archive)
    $sum = (Get-FileHash -LiteralPath (Join-Path $work $archive) -Algorithm SHA256).Hash.ToLowerInvariant()
    Copy-Item -LiteralPath (Join-Path $work $archive) -Destination (Join-Path $fix '1')
    New-File (Join-Path $fix '2') "$sum  $archive"
    $release = @{
        tag_name = 'v0.1.10'
        assets = @(
            @{ url = 'https://api.github.com/repos/kele-dev/mandor-dev/releases/assets/1'; name = $archive },
            @{ url = 'https://api.github.com/repos/kele-dev/mandor-dev/releases/assets/2'; name = "$archive.sha256" }
        )
    }
    New-File (Join-Path $fix 'release.json') ($release | ConvertTo-Json -Depth 4)

    # a: a plain install from the fixture.
    $h = Join-Path $work 'a'
    $code = Invoke-Installer $h (Join-Path $h 'bin') '' $fix
    $bin = Join-Path $h 'bin\mandor.exe'
    if ($code -eq 0 -and (Test-Path -LiteralPath $bin) -and (Get-Content -Raw -LiteralPath $bin) -eq 'fixture-binary') {
        Ok 'a: plain offline install'
    } else { Bad 'a: plain offline install' }

    # b: stale GitHub Latest leaves the installed binary alone.
    $legacy = (Get-Content -Raw -LiteralPath (Join-Path $fix 'release.json')) -replace 'v0\.1\.10', 'v0.4.0'
    New-File (Join-Path $fix 'old.json') $legacy
    New-File $bin 'existing'
    $oldFix = Join-Path $work 'old'
    Copy-Item -LiteralPath $fix -Destination $oldFix -Recurse
    Move-Item -LiteralPath (Join-Path $oldFix 'old.json') -Destination (Join-Path $oldFix 'release.json') -Force
    $code = Invoke-Installer $h (Join-Path $h 'bin') '' $oldFix
    if ($code -ne 0 -and (Get-Content -Raw -LiteralPath $bin) -eq 'existing') {
        Ok 'b: legacy Latest leaves the binary intact'
    } else { Bad 'b: legacy Latest leaves the binary intact' }

    # c: an explicit historical tag still installs.
    $code = Invoke-Installer $h (Join-Path $h 'bin') 'v0.4.0' $oldFix
    if ($code -eq 0 -and (Get-Content -Raw -LiteralPath $bin) -eq 'fixture-binary') {
        Ok 'c: explicit historical release installs'
    } else { Bad 'c: explicit historical release installs' }

    # d: a path-like MANDOR_VERSION is refused before the API URL is built.
    $bad = Join-Path $work 'd'
    $code = Invoke-Installer $bad (Join-Path $bad 'bin') '../evil?x=1' $fix
    if ($code -ne 0 -and -not (Test-Path -LiteralPath (Join-Path $bad 'bin\mandor.exe'))) {
        Ok 'd: invalid MANDOR_VERSION is refused'
    } else { Bad 'd: invalid MANDOR_VERSION is refused' }

    # e: a running/locked destination fails without leaving a partial file.
    $e = Join-Path $work 'e'
    $eDir = Join-Path $e 'bin'
    $dist = Join-Path $eDir 'mandor.exe'
    New-File $dist 'running-copy'
    $stream = [IO.File]::Open($dist, 'Open', 'ReadWrite', 'None')
    try {
        $code = Invoke-Installer $e $eDir '' $fix
    } finally {
        $stream.Dispose()
    }
    if ($code -ne 0 -and (Get-Content -Raw -LiteralPath $dist) -eq 'running-copy' -and -not (Test-Path -LiteralPath "$dist.new")) {
        Ok 'e: locked binary is not truncated or replaced'
    } else { Bad 'e: locked binary is not truncated or replaced' }
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures -gt 0) {
    Write-Host "$failures check(s) failed"
    exit 1
}
Write-Host 'all checks passed'
# The last installer run fails on purpose, and GitHub Actions passes on the last exit code it finds.
exit 0
