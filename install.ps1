[CmdletBinding()]
param(
    [string]$Version = $(if ($env:AGENT_DASHBOARD_VERSION) {
        $env:AGENT_DASHBOARD_VERSION
    } else {
        "latest"
    }),
    [string]$InstallDir = $(if ($env:AGENT_DASHBOARD_INSTALL_DIR) {
        $env:AGENT_DASHBOARD_INSTALL_DIR
    } else {
        Join-Path $env:LOCALAPPDATA "Agent Dashboard"
    }),
    [string]$ArchivePath,
    [switch]$NoShortcut,
    [switch]$SetupClaude
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
Set-StrictMode -Version 2.0

$Repository = "ProjectNeura/agent-dashboard"
$AssetName = "agent-dashboard-windows-x86_64.zip"
$StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$ShortcutPath = Join-Path $StartMenuDir "Agent Dashboard.lnk"
$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) (
    "agent-dashboard-install-" + [guid]::NewGuid().ToString("N")
)
$DownloadedArchive = Join-Path $TempDir $AssetName
$DownloadedChecksum = "$DownloadedArchive.sha256"

function Test-ArchiveChecksum {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Archive,
        [Parameter(Mandatory = $true)]
        [string]$Checksum
    )

    $ChecksumText = (Get-Content -LiteralPath $Checksum -Raw).Trim()
    $ExpectedHash = ($ChecksumText -split "\s+")[0].ToUpperInvariant()
    if ($ExpectedHash -notmatch "^[A-F0-9]{64}$") {
        throw "Release checksum is not a valid SHA-256 hash."
    }

    $ActualHash = (Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash
    if ($ActualHash -ne $ExpectedHash) {
        throw "Checksum verification failed for $AssetName."
    }
}

New-Item -ItemType Directory -Force -Path $TempDir | Out-Null

try {
    if ($ArchivePath) {
        $ResolvedArchive = (Resolve-Path -LiteralPath $ArchivePath).Path
        Copy-Item -LiteralPath $ResolvedArchive -Destination $DownloadedArchive

        $LocalChecksum = "$ResolvedArchive.sha256"
        if (Test-Path -LiteralPath $LocalChecksum) {
            Copy-Item -LiteralPath $LocalChecksum -Destination $DownloadedChecksum
            Test-ArchiveChecksum -Archive $DownloadedArchive -Checksum $DownloadedChecksum
        } else {
            Write-Warning "No checksum file found next to the offline archive."
        }
    } else {
        if ($Version -eq "latest") {
            $ReleasePath = "latest/download"
        } else {
            $ReleasePath = "download/$([uri]::EscapeDataString($Version))"
        }

        $AssetUrl = "https://github.com/$Repository/releases/$ReleasePath/$AssetName"
        Write-Host "Downloading Agent Dashboard $Version..."
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $AssetUrl -OutFile $DownloadedArchive
            Invoke-WebRequest -UseBasicParsing -Uri "$AssetUrl.sha256" -OutFile $DownloadedChecksum
        } catch {
            throw "Could not download $AssetName. Make sure the requested GitHub release exists. $($_.Exception.Message)"
        }
        Test-ArchiveChecksum -Archive $DownloadedArchive -Checksum $DownloadedChecksum
    }

    $ExtractDir = Join-Path $TempDir "package"
    Expand-Archive -LiteralPath $DownloadedArchive -DestinationPath $ExtractDir

    $DashboardSource = Get-ChildItem -LiteralPath $ExtractDir -Recurse `
        -Filter "agent-dashboard.exe" -File | Select-Object -First 1
    $BridgeSource = Get-ChildItem -LiteralPath $ExtractDir -Recurse `
        -Filter "agent-dashboard-bridge.exe" -File | Select-Object -First 1

    if (-not $DashboardSource -or -not $BridgeSource) {
        throw "The release archive does not contain both Agent Dashboard executables."
    }

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    $DashboardPath = Join-Path $InstallDir "agent-dashboard.exe"
    $BridgePath = Join-Path $InstallDir "agent-dashboard-bridge.exe"
    Copy-Item -LiteralPath $DashboardSource.FullName -Destination $DashboardPath -Force
    Copy-Item -LiteralPath $BridgeSource.FullName -Destination $BridgePath -Force
    Unblock-File -LiteralPath $DashboardPath, $BridgePath

    if (-not $NoShortcut) {
        New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null
        $Shell = New-Object -ComObject WScript.Shell
        $Shortcut = $Shell.CreateShortcut($ShortcutPath)
        $Shortcut.TargetPath = $DashboardPath
        $Shortcut.WorkingDirectory = $InstallDir
        $Shortcut.Description = "Full-screen Claude and Codex status dashboard"
        $Shortcut.Save()
    }

    if ($SetupClaude) {
        & $BridgePath setup-claude
    }

    Write-Host ""
    Write-Host "Agent Dashboard is installed."
    Write-Host "  App: $DashboardPath"
    if (-not $NoShortcut) {
        Write-Host "  Start Menu: Agent Dashboard"
    }
    if (-not $SetupClaude) {
        Write-Host "  Optional Claude setup:"
        Write-Host "    & `"$BridgePath`" setup-claude"
    }
} finally {
    if (Test-Path -LiteralPath $TempDir) {
        Remove-Item -LiteralPath $TempDir -Recurse -Force
    }
}
