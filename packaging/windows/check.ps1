<#
.SYNOPSIS
  Try the Windows download the way a person would, on a machine that didn't build it: unzip it, export a
  site with the command line, and open that site in the editor.

.EXAMPLE
  pwsh packaging/windows/check.ps1 <folder of downloads> <folder for pictures>

.DESCRIPTION
  It doesn't try SmartScreen's warning about an app nobody has signed: only a person can press Run anyway.
#>
param(
  [Parameter(Mandatory)] [string] $Downloads,
  [Parameter(Mandatory)] [string] $Pictures
)
$ErrorActionPreference = 'Stop'
$Sample = (Resolve-Path (Join-Path $PSScriptRoot '..\..\apps\webcraft-web\test\sample.webcraft')).Path
$Pictures = (New-Item -ItemType Directory -Force $Pictures).FullName
$Work = Join-Path ([System.IO.Path]::GetTempPath()) "webcraft-check-$PID"
Expand-Archive (Get-Item (Join-Path $Downloads 'webcraft-*-windows-*.zip')) $Work
$App = (Get-Item (Join-Path $Work 'webcraft-*')).FullName

& "$App\webcraft-cli.exe" --version
if ($LASTEXITCODE -ne 0) { throw 'webcraft-cli --version failed' }
& "$App\webcraft-cli.exe" export $Sample "$Work\site"
if ($LASTEXITCODE -ne 0 -or -not (Test-Path "$Work\site\index.html")) { throw 'webcraft-cli export failed' }

$Editor = Start-Process "$App\webcraft.exe" -ArgumentList "`"$Sample`"" -PassThru
foreach ($i in 1..60) {
  Start-Sleep 1
  $Editor.Refresh()
  if ($Editor.HasExited) { throw "webcraft.exe stopped with exit code $($Editor.ExitCode) before it showed a window" }
  if ($Editor.MainWindowTitle -like '*WebCraft*') { break }
}
Start-Sleep 10
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$Screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$Picture = [System.Drawing.Bitmap]::new($Screen.Width, $Screen.Height)
[System.Drawing.Graphics]::FromImage($Picture).CopyFromScreen($Screen.Location, [System.Drawing.Point]::Empty, $Screen.Size)
$Picture.Save((Join-Path $Pictures 'app.png'))

$Editor.Refresh()
if ($Editor.HasExited) { throw "webcraft.exe stopped with exit code $($Editor.ExitCode) after it showed its window" }
if ($Editor.MainWindowTitle -notlike '*WebCraft*') { throw 'webcraft.exe showed no window in a minute' }
if (-not $Editor.Responding) { throw 'webcraft.exe is not responding' }
Stop-Process $Editor
Write-Output "ok: the editor opened a site ($($Editor.MainWindowTitle))"
