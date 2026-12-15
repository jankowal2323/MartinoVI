<#
.SYNOPSIS
Starts the title with a Legion Go profile and logs every frame to a CSV
(LARP_FRAMETIME_LOG), for before/after measurements on the handheld.
.EXAMPLE
.\scripts\legion-go-run.ps1 -Game 'E:\Games\Title\game_scarlett_master.exe' -Profile 720p -Fsr 3.1
.\scripts\legion-go-run.ps1 -Game ... -Profile 1080p -Fsr 4 -FsrPath D:\fsr4-int8
Afterwards: python scripts\frametime_stats.py <log> --skip-s 30
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Game,
    [ValidateSet('720p', '1080p')] [string]$Profile = '720p',
    [ValidateSet('auto', '4', '3.1', '2', 'off')] [string]$Fsr = '3.1',
    # Folder with amd_fidelityfx_loader_dx12.dll (and, for FSR 4 on RDNA 3, a
    # user-supplied amd_fidelityfx_upscaler_dx12.dll). Defaults to .\fsr.
    [string]$FsrPath,
    [ValidateSet('native', 'ultra quality', 'quality', 'balanced', 'performance', 'ultra performance')]
    [string]$Mode,
    [ValidateSet('full', '1 level down', '2 levels down')] [string]$TextureDetail = '1 level down',
    [string]$Log,
    [int]$Seconds = 0,
    [string]$Exe = (Join-Path $PSScriptRoot '..\vodka.exe')
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$root = Split-Path $Exe
if (-not $FsrPath) { $FsrPath = Join-Path $root 'fsr' }
if (-not $Mode) { $Mode = if ($Profile -eq '720p') { 'quality' } else { 'performance' } }
if (-not $Log) { $Log = Join-Path $root ("frametimes-{0}-fsr{1}-{2:yyyyMMdd-HHmmss}.csv" -f $Profile, $Fsr, (Get-Date)) }

$env:LARP_RESOLUTION = if ($Profile -eq '720p') { '1280x720' } else { '1920x1080' }
$env:LARP_FRAME_RATE = '30'
$env:LARP_DISPLAY_MODE = 'borderless'
$env:LARP_TEXTURE_DETAIL = $TextureDetail
$env:LARP_PERF_OVERLAY = 'simple'
$env:LARP_FRAMETIME_LOG = $Log
# NVIDIA-only paths stay off on the handheld.
$env:LARP_FRAME_GENERATION = 'off'
$env:LARP_REFLEX = 'off'
Remove-Item Env:LARP_DLSS_PATH, Env:LARP_STREAMLINE_DIR, Env:LARP_MFG_UNLOCKER -ErrorAction SilentlyContinue
if ($Fsr -eq 'off') {
    $env:LARP_UPSCALER = 'off'
} else {
    $env:LARP_UPSCALER = 'fsr'
    $env:LARP_UPSCALER_SCALE = $Mode
    $env:LARP_FSR_PATH = $FsrPath
    $env:LARP_FSR_VERSION = $Fsr
}

Write-Host "VODKA Legion Go: $Profile/30, FSR $Fsr ($Mode), textures $TextureDetail"
Write-Host "frame log: $Log"
$p = Start-Process -FilePath $Exe -ArgumentList @('run', "`"$Game`"", '--execute', '--console', 'series-s', '--', '-skipToIIS') -PassThru -NoNewWindow
if ($Seconds -gt 0) {
    if (-not $p.WaitForExit($Seconds * 1000)) { Stop-Process -Id $p.Id }
} else {
    $p.WaitForExit()
}
Write-Host "exit code $($p.ExitCode); log $Log"
