# GLS — GalaxyLocalServer

**Host, manage, and share Minecraft servers from your own Windows PC in one click — 100% free & open source.**

- 🌐 **Official Website**: https://galaxylocalserver.pages.dev/
- 📺 **Installation Tutorial (YouTube)**: https://www.youtube.com/@GamingGalaxyonYT
- 💬 **Discord Support & Community**: https://discord.gg/ssCWwSS2gN

---

## ✨ Key Features

- **1-Click Server Creation & Live Versions**: Supports **Paper**, **Purpur**, **Fabric**, and **Vanilla** with automatic `server.jar` download, `eula=true`, and automatic free port assignment.
- **No-Login Public Hosting + Playit.gg**:
  - **Start Instant IP (No Login)**: Uses Pinggy over Windows OpenSSH for an instant public IP with a 60-minute countdown & auto-reconnect *(note: free Pinggy assigns a random `host:port` that cannot be customized)*.
  - **Playit.gg**: 1-time free setup gives you a **permanent `.joinmc.link` IP** that stays the same across restarts.
  - **Local Join Address**: Join locally using `GalaxyLocalServer:<port>`.
- **1-Click Plugin Starter Packs & Modrinth**: Search and install Modrinth plugins/mods directly, or install **SMP Pack** (`EssentialsX`, `LuckPerms`, `Vault`, `ViaVersion`), **Voice Chat** (`Simple Voice Chat`), or **Anti-Lag** (`Spark`, `Chunky`) in one click.
- **Visual `server.properties`, Whitelist & Resource Pack Editor**: Toggle Online Mode, PvP, Whitelist, add/remove whitelisted players, and set Resource Pack URL + 1-click SHA-1 hash calculation.
- **Crash Reason Auto-Detector**: Automatically detects common crash causes (*Port already in use*, *Out of RAM*, *Wrong Java version*, *Missing dependency*) right above the console.
- **Server MOTD + ImageMOTD**: Live Minecraft color-code MOTD preview + 64×64 `server-icon.png` uploader + 1-click MiniMOTD plugin installer.
- **Worlds, Backups & File Manager**: Upload `.zip` worlds (with safe Bin archive), create/restore local backups, and edit YAML/JSON/properties files with syntax highlighting.
- **6 Themes + Low-RAM Mode**: Liquid Glass, Minecraft, Sakura, Cyberpunk, GTA 6 Vice City, and more, with optional ambient BGM and interactive desktop pets.

---

## 📥 Installation Steps

1. **Watch the Video Tutorial**: Check [GamingGalaxy on YouTube](https://www.youtube.com/@GamingGalaxyonYT) for the full visual walkthrough.
2. **Download the Installer**: Grab `GLS-Setup-v1.0.0.exe` (~3 MB) from the [Releases](https://github.com/gaminggalaxyofficial121-prog/GLS/releases/latest) page or [gls-website-9op.pages.dev](https://galaxylocalserver.pages.dev/).
3. **Windows SmartScreen ("Publisher: Unknown")**:
   - Because GLS is a **100% free, open-source project** without a paid commercial Authenticode code-signing certificate ($300–$500/year), Windows SmartScreen shows **"Windows protected your PC / Publisher: Unknown"**.
   - Click **More info → Run anyway** to run the installer.
4. **Java 21+ Check**:
   - The installer automatically checks for **Java 21+**. If not found, click **Yes** when prompted to auto-install Adoptium Temurin 21.
5. **Create & Share**:
   - Open GLS → **Create New Server** → pick Paper/Purpur/Fabric/Vanilla → click **▶ Play** → open **Network** tab to get your public IP for friends!

---

## 🛡️ VirusTotal Scan & Transparency (`4 / 64`)

- **Latest Scan (`GLS-Setup-v1.0.0.exe`)**: [View VirusTotal Report](https://www.virustotal.com/gui/file/da9d8138474e839e28b0c60c2880223c746af30c8d5ea1e60ace1c5055c21a38)
- **SHA-256**: `da9d8138474e839e28b0c60c2880223c746af30c8d5ea1e60ace1c5055c21a38`
- **Detection Ratio**: `4 / 64` (60 clean, including **Microsoft Defender, Malwarebytes, BitDefender, Google, Sophos, Symantec, McAfee, TrendMicro, SentinelOne**).

**Why do 4 generic heuristic scanners flag it?**
- 4 automated AI/ML engines (`Arctic Wolf`, `CrowdStrike Falcon grayware_confidence_60%`, `SecureAge`, `Trapmine`) commonly flag unsigned NSIS + Rust installers that invoke PowerShell (to check/install Java 21+ and add `127.0.0.1 GalaxyLocalServer` to `hosts`) and launch `ssh.exe` / `playit.exe` for public tunnels.
- Every single line of code is published in this repository so you can verify everything or build your own `.exe` from source below.

---

## 🛠️ Build From Source (For Developers)

Requirements: **Rust (MSVC toolchain)** + **Windows 10/11** + **NSIS** (optional, for installer).

```powershell
git clone https://github.com/gaminggalaxyofficial121-prog/GLS.git
cd GLS/src-tauri
cargo build --release
```

The compiled executable will be at `src-tauri/target/release/localserver.exe`.
