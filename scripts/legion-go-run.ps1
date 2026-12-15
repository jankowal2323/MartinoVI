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
    # Replay the title's whole pipeline creation list at the menu (83k on
    # 1.0.2.1). On a 16 GB handheld that runs at 2 workers for hours, so the
    # profile compiles on first use instead (LARP_LAZY_PIPELINES=1).
    [switch]$FullPipelineReplay,
    # Hardware ray tracing off (LARP_RT=off): rays trace an empty structure.
    [switch]$NoRayTracing,
    # D3D12 device-removed data (breadcrumbs, page faults) for a GPU hang.
    [switch]$Dred,
    # Layer and title memory targets (vodka run --card-budget / --stream-budget), MB.
    [int]$CardBudget = 0,
    [int]$StreamBudget = 0,
    [string]$Exe = (Join-Path $PSScriptRoot '..\martinovi.exe')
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
$env:LARP_LAZY_PIPELINES = if ($FullPipelineReplay) { '0' } else { '1' }
# Free physical RAM sits under 1 GB at the menu on 16 GB: gate the compile by
# commit headroom only (as larp-amd does) and use AMD's maximum of 8 workers.
$env:LARP_PIPELINE_MEMORY_GATE = 'commit'
$env:LARP_PIPELINE_WORKERS = '8'
if ($NoRayTracing) { $env:LARP_RT = 'off' } else { Remove-Item Env:LARP_RT -ErrorAction SilentlyContinue }
if ($Dred) { $env:LARP_D3D12_DRED = '1' } else { Remove-Item Env:LARP_D3D12_DRED -ErrorAction SilentlyContinue }
# NVIDIA-only paths stay off on the handheld.
$env:LARP_FRAME_GENERATION = 'off'
$env:LARP_REFLEX = 'off'
Remove-Item Env:LARP_DLSS_PATH, Env:LARP_STREAMLINE_DIR, Env:LARP_MFG_UNLOCKER -ErrorAction SilentlyContinue
if ($Fsr -eq 'off') {
    $env:LARP_UPSCALER = 'off'
} else {
    $env:LARP_UPSCALER = 'fsr'
    # The variable takes the render scale as a number (0.33 to 1.0).
    $scale = @{ 'native' = '1.0'; 'ultra quality' = '0.77'; 'quality' = '0.6667'; 'balanced' = '0.58'; 'performance' = '0.5'; 'ultra performance' = '0.334' }
    $env:LARP_UPSCALER_SCALE = $scale[$Mode]
    $env:LARP_FSR_PATH = $FsrPath
    $env:LARP_FSR_VERSION = $Fsr
}

Write-Host "MartinoVI Legion Go: $Profile/30, FSR $Fsr ($Mode), textures $TextureDetail"
Write-Host "frame log: $Log"
$console = [IO.Path]::ChangeExtension($Log, '.log')
Write-Host "console log: $console"
$runArgs = @('run', "`"$Game`"", '--execute', '--console', 'series-s')
if ($CardBudget -gt 0) { $runArgs += @('--card-budget', "$CardBudget") }
if ($StreamBudget -gt 0) { $runArgs += @('--stream-budget', "$StreamBudget") }
$runArgs += @('--', '-skipToIIS')
$p = Start-Process -FilePath $Exe -ArgumentList $runArgs `
    -PassThru -NoNewWindow -RedirectStandardOutput $console -RedirectStandardError "$console.err"
if ($Seconds -gt 0) {
    if (-not $p.WaitForExit($Seconds * 1000)) { Stop-Process -Id $p.Id }
} else {
    $p.WaitForExit()
}
Write-Host "exit code $($p.ExitCode); log $Log"
