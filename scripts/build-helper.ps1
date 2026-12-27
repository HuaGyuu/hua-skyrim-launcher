param(
    [string]$Configuration = "Release"
)

$ErrorActionPreference = "Stop"
$projectRoot = Split-Path -Parent $PSScriptRoot
$helperRoot = Join-Path $projectRoot "helper"
$buildDir = Join-Path $helperRoot "build-ninja"

$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path -LiteralPath $vswhere)) {
    throw "vswhere.exe not found. Install Visual Studio with the C++ workload first."
}
$vsRoot = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vsRoot) {
    throw "No Visual Studio installation with C++ tools was found."
}
$vsRoot = $vsRoot.Trim()
$vsDevCmd = Join-Path $vsRoot "Common7\Tools\VsDevCmd.bat"
$cmake = Join-Path $vsRoot "Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe"
if (-not (Test-Path -LiteralPath $cmake)) {
    $cmakeCommand = Get-Command cmake -ErrorAction SilentlyContinue
    if (-not $cmakeCommand) { throw "CMake was not found." }
    $cmake = $cmakeCommand.Source
}

$configure = "`"$vsDevCmd`" -arch=x64 -host_arch=x64 -no_logo && `"$cmake`" -S `"$helperRoot`" -B `"$buildDir`" -G Ninja -DCMAKE_BUILD_TYPE=$Configuration && `"$cmake`" --build `"$buildDir`""
cmd.exe /d /s /c $configure
if ($LASTEXITCODE -ne 0) {
    throw "Helper build failed with exit code $LASTEXITCODE."
}

$sdkBin = Join-Path $projectRoot "third_party\usvfs-sdk\bin"
$helperBin = Join-Path $helperRoot "bin"
New-Item -ItemType Directory -Force -Path $helperBin | Out-Null
Copy-Item -LiteralPath (Join-Path $sdkBin "usvfs_x64.dll") -Destination $helperBin -Force
Copy-Item -LiteralPath (Join-Path $sdkBin "usvfs_proxy_x64.exe") -Destination $helperBin -Force

Write-Host "Helper built: $(Join-Path $helperBin 'hua_launch_helper.exe')"
