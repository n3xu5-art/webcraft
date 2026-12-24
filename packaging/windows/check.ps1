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
if ($Editor.MainWindowTitle -notlike '*WebCraft*') { throw 'webcraft.exe showed no window in a minute' }
Start-Sleep 10

# The window's own words, as a screen reader hears them: the status line says the site is open.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
$Window = [System.Windows.Automation.AutomationElement]::FromHandle($Editor.MainWindowHandle)
$Said = $Window.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }
Write-Output "The window says: $($Said -join ' | ')"

$Rect = $Window.Current.BoundingRectangle
$Picture = [System.Drawing.Bitmap]::new([int]$Rect.Width, [int]$Rect.Height)
[System.Drawing.Graphics]::FromImage($Picture).CopyFromScreen([int]$Rect.X, [int]$Rect.Y, 0, 0, $Picture.Size)
$Picture.Save((Join-Path $Pictures 'app.png'))
# An editor that draws nothing is one or two flat colours. Every fifth pixel each way is plenty to tell.
$Colours = @{}
for ($x = 0; $x -lt $Picture.Width; $x += 5) { for ($y = 40; $y -lt $Picture.Height; $y += 5) { $Colours[$Picture.GetPixel($x, $y).ToArgb()] = 1 } }

$Editor.Refresh()
if ($Editor.HasExited) { throw "webcraft.exe stopped with exit code $($Editor.ExitCode) after it showed its window" }
if (-not $Editor.Responding) { throw 'webcraft.exe is not responding' }
if ($Said -notcontains 'Opened: Test site') { throw 'the window does not say that the site is open' }
if ($Colours.Count -lt 10) { throw "webcraft.exe drew an empty window ($($Colours.Count) colours)" }
Stop-Process $Editor
Write-Output "ok: the editor opened a site ($($Colours.Count) colours)"
