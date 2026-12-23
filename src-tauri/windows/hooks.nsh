!macro NSIS_HOOK_PREINSTALL
  nsExec::ExecToStack 'powershell -NoProfile -ExecutionPolicy Bypass -Command "$$h = Join-Path $$env:SystemRoot $\"System32\drivers\etc\hosts$\"; if (Test-Path $$h) { $$c = Get-Content $$h -Raw -ErrorAction SilentlyContinue; if ($$c -notmatch $\"GalaxyLocalServer$\") { Add-Content -Path $$h -Value $\"`r`n127.0.0.1 GalaxyLocalServer$\" -ErrorAction SilentlyContinue } }"'
  Pop $2
  nsExec::ExecToStack 'powershell -NoProfile -ExecutionPolicy Bypass -Command "$$found = $$false; if (Get-Command java -ErrorAction SilentlyContinue) { $$v = (& java -version 2>&1 | Out-String); if ($$v -match $\"version[^\d]*(\d+)\") { if ([int]$$matches[1] -ge 21) { $$found = $$true } } }; if (-not $$found) { $$dirs = @($$env:ProgramFiles + $\"\Eclipse Adoptium$\", $$env:ProgramFiles + $\"\Java$\", $$env:ProgramFiles + $\"\Microsoft$\"); foreach ($$d in $$dirs) { if (Test-Path $$d) { if (Get-ChildItem $$d -Directory -ErrorAction SilentlyContinue | Where-Object { $$_.Name -match $\"jdk-?(2[1-9]|[3-9]\d)\" }) { $$found = $$true; break } } } }; if ($$found) { exit 0 } else { exit 1 }"'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_YESNO|MB_ICONEXCLAMATION "Java 21+ is required to run Minecraft servers in GLS, and was not detected on your PC.$\r$\n$\r$\nClick YES to install Java 21 (Adoptium Temurin) now, or NO to continue installing GLS anyway." IDYES _gls_install_java IDNO _gls_skip_java
    _gls_install_java:
      nsExec::ExecToStack 'powershell -NoProfile -ExecutionPolicy Bypass -Command "try { $$u = (Invoke-RestMethod $\"https://api.adoptium.net/v3/assets/latest/21/hotspot?architecture=x64&image_type=jdk&os=windows&vendor=eclipse$\" -TimeoutSec 20).binary.installer.link; $$msi = Join-Path $$env:TEMP $\"temurin21.msi$\"; Invoke-WebRequest -Uri $$u -OutFile $$msi -UseBasicParsing; Start-Process msiexec.exe -ArgumentList $\"/i$\", $$msi -Wait } catch { Start-Process $\"https://adoptium.net/temurin/releases/?version=21&os=windows&arch=x64$\" }"'
      Pop $1
    _gls_skip_java:
  ${EndIf}
  nsExec::ExecToStack 'powershell -NoProfile -ExecutionPolicy Bypass -Command "try { $$dir = Join-Path $$env:APPDATA $\"LOCALSERVER$\"; New-Item -ItemType Directory -Force $$dir | Out-Null; $$dst = Join-Path $$dir $\"playitd.exe$\"; if (-not (Test-Path $$dst)) { Invoke-WebRequest -Uri $\"https://github.com/playit-cloud/playit-agent/releases/latest/download/playitd-windows-x86_64-signed.exe$\" -OutFile $$dst -UseBasicParsing -TimeoutSec 60 } } catch {}"'
  Pop $3
!macroend
