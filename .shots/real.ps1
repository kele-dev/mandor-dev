# Starts the installed Mandor on the runner and saves pictures of the real window.
param([string]$Out)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force $Out | Out-Null
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force -ErrorAction Stop } catch { "resolution: $_" | Tee-Object -Append "$Out\log.txt" }
$setup = Get-ChildItem installer -Filter *-setup.exe | Select-Object -First 1
Start-Process $setup.FullName -ArgumentList "/S" -Wait
$exe = Get-ChildItem $env:LOCALAPPDATA -Recurse -Depth 3 -Filter "mandor*.exe" -ErrorAction SilentlyContinue | Where-Object { $_.Name -match "^mandor(-dev|-app)?\.exe$" }
"found: $($exe.FullName -join ', ')" | Tee-Object -Append "$Out\log.txt"
Get-ChildItem ($exe | Select-Object -First 1).DirectoryName | Select-Object Name, Length | Out-String | Tee-Object -Append "$Out\log.txt"
Start-Sleep 2
# The stand-in agent, found like the real one.
New-Item -ItemType Directory -Force C:\contoh\bin | Out-Null
Copy-Item .shots\codex.mjs C:\contoh\bin\codex.mjs
Set-Content C:\contoh\bin\codex.cmd "@node `"%~dp0codex.mjs`" %*"
$env:PATH = "C:\contoh\bin;$env:PATH"
# Notifications are off on this machine.
New-ItemProperty -Force "HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications" -Name ToastEnabled -Value 1 -PropertyType DWord | Out-Null
New-Item -Force "HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings" | Out-Null
New-ItemProperty -Force "HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings" -Name NOC_GLOBAL_SETTING_TOASTS_ENABLED -Value 1 -PropertyType DWord | Out-Null
# A made-up key for the stand-in, which talks to nobody.
$env:CODEX_API_KEY = "contoh-bukan-kunci-sungguhan"; $env:OPENAI_API_KEY = $env:CODEX_API_KEY
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
foreach ($hive in "HKCU", "HKLM") {
  $key = "${hive}:\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
  New-Item -Force $key | Out-Null
  New-ItemProperty -Force $key -Name "mandor-dev.exe" -Value "--remote-debugging-port=9222" | Out-Null
}
$main = $exe | Sort-Object Length -Descending | Select-Object -First 1
$p = Start-Process $main.FullName -PassThru
Start-Sleep 12
"running: $(-not $p.HasExited)" | Tee-Object -Append "$Out\log.txt"
Get-Process | Where-Object { $_.MainWindowTitle } | Select-Object Id, ProcessName, MainWindowTitle | Out-String | Tee-Object -Append "$Out\log.txt"
node .shots/real5.mjs $Out $main.FullName
Get-Process mandor-dev -ErrorAction SilentlyContinue | Stop-Process -Force
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
