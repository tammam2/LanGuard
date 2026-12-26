# LanGuard

**Zero-Leak LAN Gaming Control Center for Windows 10/11** — built with **Rust + Tauri v2**.

LanGuard brings Radmin-style LAN discovery, live ping, and right-click IP tools to **real local Wi-Fi hotspots and LANs**, while blocking 100% of background internet usage via ephemeral **Windows Filtering Platform (WFP)** dynamic sessions so connected PCs never burn the host's mobile data.

## Key Features
- **Ephemeral WFP Data Blocker & Dead-Man's Switch:** Uses `FWPM_SESSION_FLAG_DYNAMIC` to block non-LAN IPv4 & IPv6 traffic while keeping all RFC 1918 LAN subnets, multicast, and broadcast wide open. Automatically vanishes on app exit, crash, or Wi-Fi SSID switch — zero leftover firewall rules.
- **Host Admin Control Plane:** PIN-protected Host room lets the Host toggle any connected PC between `LAN-Only`, `Timed Peek`, `App-Only`, or `Full Internet`, and approve/deny client access requests in real time.
- **Smart Auth Detection:** Detects known game launchers (`steam.exe`, `EpicGamesLauncher.exe`, `MinecraftLauncher.exe`, etc.) while blocked and offers one-click 30s App-Only Auth Peeks.
- **One-Click Ephemeral Game Firewall Unblocker & Per-Game Profiles:** Temporarily allows any game `.exe` over LAN without leaving permanent Windows Firewall clutter.
- **Auto LAN Connection Fixer:** Switches Public hotspots to Private, sets active Wi-Fi adapter metric to `1` (preventing WSL/VirtualBox/VPN conflicts), checks AP Isolation, and snapshots original settings for automatic restore.
- **Radmin-Style Lobby:** Zero-config UDP discovery, app-level UDP ping + jitter/loss, Active Game Server Scanner (`Copy IP:Port`), LAN Broadcast Relay, and right-click menu (`Copy IP`, `Ping in CMD`, `Send File / Mod`, `Admin Controls`).
- **LAN File & Mod Drop:** Direct full-speed TCP file transfer over Wi-Fi (`Downloads\LanGuard Drops`).
- **Offline PC Hotspot Mode:** Spins up a real WPA2 hotspot on laptops using Windows Wi-Fi Direct Legacy AP with zero internet required.

## How to Compile on GitHub (No Local Rust Needed)
1. Create a new repository on GitHub (e.g. `LanGuard`).
2. Extract `LanGuard.zip` and push all files (including `.github/workflows/build-windows.yml`) to the `main` branch.
3. Open your repository on GitHub and click the **Actions** tab.
4. Click **Build LanGuard (Windows)** (it starts automatically on push, or click **Run workflow** manually).
5. When the build finishes (~5–8 minutes), scroll to **Artifacts** at the bottom of the workflow run and download **`LanGuard-Windows-x64`**, which contains:
   - `LanGuard.exe` (standalone portable executable)
   - `LanGuard_1.0.0_x64-setup.exe` (NSIS installer)
   - `LanGuard_1.0.0_x64_en-US.msi` (MSI installer)
6. Optional: Push a version tag (`git tag v1.0.0 && git push origin v1.0.0`) to automatically publish a GitHub Release with the installers attached.
