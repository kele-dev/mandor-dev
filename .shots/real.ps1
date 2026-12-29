# Starts the installed Mandor on the runner and saves pictures of the real window.
param([string]$Out)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force $Out | Out-Null
try { Set-DisplayResolution -Width 1600 -Height 1000 -Force -ErrorAction Stop } catch { "resolution: $_" | Tee-Object -Append "$Out\log.txt" }
$setup = Get-ChildItem installer -Filter *-setup.exe | Select-Object -First 1
Start-Process $setup.FullName -ArgumentList "/S" -Wait
$exe = Get-ChildItem $env:LOCALAPPDATA -Recurse -Depth 3 -Filter "mandor*.exe" -ErrorAction SilentlyContinue | Where-Object { $_.Name -match "^mandor(-dev|-app)?\.exe$" }
"found: $($exe.FullName -join ', ')" | Tee-Object -Append "$Out\log.txt"
Get-ChildItem ($exe | Select-Object -First 1).DirectoryName | Select-Object Name, Length | Out-String | Tee-Object -Append "$Out\log.txt"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
$main = $exe | Sort-Object Length -Descending | Select-Object -First 1
$p = Start-Process $main.FullName -PassThru
Start-Sleep 12
"running: $(-not $p.HasExited)" | Tee-Object -Append "$Out\log.txt"
Get-Process | Where-Object { $_.MainWindowTitle } | Select-Object Id, ProcessName, MainWindowTitle | Out-String | Tee-Object -Append "$Out\log.txt"
node .shots/real.mjs $Out
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
