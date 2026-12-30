<div align="center">
  <img src="public/app-icon.png" alt="LanGuard Logo" width="110" />

  # LanGuard

  **Zero-Leak LAN Gaming Control Center & High-Speed Offline File Drop**  
  for **Windows 10/11**, **Android Phones**, and **Android TV / TV Boxes**

  <p>
    <a href="https://github.com/tammam2/LanGuard/releases/latest">
      <img src="https://img.shields.io/github/v/release/tammam2/LanGuard?style=for-the-badge&color=10b981&label=Latest%20Release" alt="Latest Release" />
    </a>
    <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 10/11" />
    <img src="https://img.shields.io/badge/Android-8.0%2B%20(Phone)-3DDC84?style=for-the-badge&logo=android&logoColor=white" alt="Android Phone" />
    <img src="https://img.shields.io/badge/Android%20TV-5.0%2B%20(TV%20Box)-F59E0B?style=for-the-badge&logo=android&logoColor=white" alt="Android TV Box" />
  </p>

  <p>
    <a href="https://github.com/tammam2/LanGuard/releases/latest"><strong>⬇ Download Latest Release</strong></a>
    &nbsp;•&nbsp;
    <a href="#-features">Features</a>
    &nbsp;•&nbsp;
    <a href="#-screenshots">Screenshots</a>
    &nbsp;•&nbsp;
    <a href="#-platforms">Platforms</a>
    &nbsp;•&nbsp;
    <a href="#-security--reliability">Security</a>
  </p>
</div>

---

**LanGuard** turns any local Wi-Fi network, router, or mobile hotspot into a fast, zero-internet LAN hub for gaming and file sharing. It blocks background internet usage with ephemeral **Windows Filtering Platform (WFP)** rules so players never burn mobile data, while giving you full-speed local transfers between **PCs, Phones, and Android TV Boxes** — with **0 B of internet required**.

---

## ✨ Features

### 🛡️ Zero-Leak LAN Gaming (Windows)
- **Ephemeral WFP Data Blocker & Dead-Man's Switch** — Uses `FWPM_SESSION_FLAG_DYNAMIC` to block non-LAN IPv4 & IPv6 traffic while keeping RFC 1918 subnets, loopback (`::1`), link-local (`fe80::/10`), multicast, and broadcast open. Rules vanish automatically on exit, crash, or Wi-Fi SSID change.
- **Smart Auth Detection** — Detects known launchers (`Steam`, `Epic Games`, `Minecraft`, etc.) while blocked and offers one-click 30-second App-Only Auth Peeks.
- **Auto LAN Connection Fixer** — Switches Public networks to Private, sets active adapter metric to `1` (preventing WSL/VPN/Radmin conflicts), checks AP Isolation, and snapshots original settings for clean restore.
- **Offline PC Hotspot Mode** — Creates a local WPA2 hotspot directly on laptops using Windows Wi-Fi Direct Legacy AP with zero internet needed.
- **LAN Broadcast Relay** — Forwards game LAN discovery beacons strictly to your physical subnet with built-in packet deduplication and rate limiting.

### ⚡ High-Speed File, Folder & App Drop
- **Direct LAN Transfers** — Full-speed TCP transfers over Wi-Fi/Ethernet between Windows, Android Phones, and Android TV Boxes — single files, multi-file batches, entire folders, text snippets, and installed APKs / split bundles (`.apks`).
- **Single Prompt for Multi-File Batches** — Sending multiple files (e.g., 3 photos) triggers one unified Allow / Reject / Trust-5-Min approval prompt instead of asking per file.
- **Resume & Reliability** — Interrupted single-file (`.lgpart`) and folder transfers (`skip_files`) resume cleanly without re-sending completed data, plus SHA-256 verification.
- **Smart Compression & Speed Cap** — Optional on-the-fly `deflate` compression (automatically skips already-compressed media/archives) and configurable bandwidth caps (`Unlimited`, `5`, `10`, `25`, `50` MB/s) so background transfers never spike game ping.
- **Optional LAN TLS Encryption** — ECDSA P-256 self-signed TLS encryption on port `45460` with device pairing codes, alongside a legacy plaintext toggle for older clients.
- **Bidirectional Self-Share (Port 45458)** — Share the app over local Wi-Fi via QR code or browser link, with an optional PIN-protected **Browser Upload** card so any device without LanGuard can send files straight to your PC.

### 📺 Dedicated LanGuard TV Box Edition
<p align="center">
  <img src="android/app/src/tv/res/drawable-xhdpi/tv_banner.png" alt="LanGuard TV Banner" width="320" />
</p>

- **Built for Android TV & Older TV Boxes (`Android 5.0+` / `minSdk 21`)** — Signed with v1 + v2 schemes and legacy launcher icons to install cleanly on older MXQ 4K / Rockchip boxes using the standard package installer.
- **10-Foot Remote / D-Pad UI** — Landscape layout with persistent left rail (`Drop`, `Transfers`, `Apps`, `Settings`), bold emerald focus rings, double-Back exit, and an auto-focused Allow/Reject incoming dialog.
- **TV-Friendly Defaults** — Saves received files directly into `Downloads` (no nested subfolder) with subfolder auto-sort disabled by default.
- **Settings → TV Box App** — Both Windows and Android Phone include a clean dedicated sub-panel inside Settings to cache the TV APK, generate its own `/tv` QR code, share it, or send it directly to discovered TV peers.

---

## 📸 Screenshots

| Lobby & Live Peers (`TV` / `Phone` / `PC` Badges) | File, Folder & Text Drop |
| :---: | :---: |
| ![LanGuard Lobby & Peers](assets/screenshots/lobby.png) | ![LanGuard File & Game Drop](assets/screenshots/file-drop.png) |

---

## 📦 Platforms

Grab the latest release files from **[GitHub Releases](https://github.com/tammam2/LanGuard/releases/latest)**:

| Platform | File | Requirements |
| :--- | :--- | :--- |
| **Windows Installer** | `LanGuard-Windows-v2.1.1-Setup.exe` | Windows 10 / 11 (x64) |
| **Windows Portable** | `LanGuard.exe` / `LanGuard-Windows-v2.1.1.exe` | Windows 10 / 11 (x64) |
| **Android Phone** | `LanGuard-Android-v2.1.1.apk` | Android 8.0+ (`com.languard.drop`) |
| **Android TV / Box** | `LanGuard-TV-v2.1.1.apk` | Android 5.0+ (`com.languard.drop.tv`) |
| **Checksums** | `SHA256SUMS.txt` | Verified automatically by in-app updaters |

---

## 🔐 Security & Reliability
- **Receiver-Enforced Approvals** — Incoming files strictly follow the receiver's own policy (`Always Ask`, `Auto-Accept Trusted`, `Auto-Accept All`); senders cannot bypass approval prompts.
- **Verified Auto-Updates** — Both Windows and Android updaters verify downloaded releases against `SHA256SUMS.txt` before launching the installer.
- **Source-IP Validation & Bounded Reads** — UDP transfer controls (`pause` / `resume` / `cancel`) verify the sender IP matches the active transfer, and protocol headers enforce 16 KB size limits with timeouts.
- **Strict Tauri CSP & Safe File Handling** — Enforces a locked-down Content Security Policy, Windows reserved-filename sanitization, and protects pre-existing folders on cancelled transfers.
- **Resilient LAN Discovery** — Auto-rebinding UDP sockets with rate-limited unicast echo ensure both devices discover each other reliably even across Wi-Fi roams or asymmetric routers.
- **Flat Idle Footprint** — Closing the Windows window destroys the WebView2 UI immediately and keeps the pure-Rust backend + tray icon running silently at minimal RAM.

---

<div align="center">
  <sub>Made by <strong>Tammam Jahjah</strong> • <a href="https://github.com/tammam2/LanGuard/releases/latest">Releases</a></sub>
</div>
