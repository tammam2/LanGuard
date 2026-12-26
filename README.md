# LanGuard v2.0.0 — 100% Pure Rust + GPUI

Zero-leak LAN gaming control center, LAN connection fixer, offline hotspot host, and high-speed LAN File/Folder/Text Drop for Windows — rewritten from scratch in **100% Pure Rust + GPUI** (no Tauri, no WebView2, no Node.js, no PowerShell) alongside the companion **LanGuard Drop** Android app (`android/`).

## Highlights in v2.0.0
- **100% Native Rust + GPUI (`gpui 0.3.0`)**: Direct GPU rendering, flat ~25–45 MB RAM footprint, instant startup, zero WebView2 garbage-collection spikes.
- **Zero PowerShell Anywhere**:
  - **LAN Fixer**: Native Win32 (`GetAdaptersAddresses`, `SetIpInterfaceEntry`, `WlanQueryInterface`, `INetworkListManager`, `INetFwPolicy2`/`INetFwRule`).
  - **Laptop Hotspot**: Native WinRT (`NetworkOperatorTetheringManager` + `WiFiDirectAdvertisementPublisher`) and Win32 Service Control Manager (`icssvc`).
  - **Zero-Leak Data Blocker**: Native Windows Filtering Platform (WFP) dynamic session with automatic dead-man's switch rollback.
- **Self-Share Client Firewall Fix**: Automatically opens and cleans up the Windows Defender Firewall inbound rule (`LanGuard-SelfShare-In`, TCP `45458`, all profiles) so nearby devices can open the QR download page even when your PC is a client on someone else's Wi-Fi.
- **Native GPUI Unfocused Incoming Popup**: Bottom-right always-on-top `WindowKind::PopUp` notification window with `Allow`, `Allow 5m`, and `Reject` when the main window is unfocused or minimized.
- **Full Wire Compatibility**: Identical UDP `45454`/`45455` and TCP `45457`/`45458` protocols for seamless PC ↔ Android transfers.

## Build (Windows)
```cmd
cargo build --release
```
Output binary: `target\release\LanGuard.exe` (embeds Administrator manifest & icon automatically via `build.rs`).

## Author
Created by **Tammam Jahjah**.
