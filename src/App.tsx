import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  CheckCircle2,
  Clipboard,
  Copy,
  ExternalLink,
  File,
  Folder,
  FolderOpen,
  Gamepad2,
  HardDriveUpload,
  Link2,
  Lock,
  Network,
  Plus,
  Radio,
  RefreshCw,
  RotateCcw,
  Save,
  Send,
  Settings,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  Trash2,
  Unlock,
  Wifi,
  Wrench,
  X,
  XCircle,
  Zap,
} from "lucide-react";
import { api } from "./api";
import type {
  AppSettings,
  AppSnapshot,
  BlockedAppEvent,
  FileTransferProgress,
  GameProfile,
  LanHealthReport,
  PeerInfo,
  PendingIncomingTransfer,
} from "./types";

type TabId = "lobby" | "games" | "fixer" | "files" | "settings";
type TransferFilter = "all" | "receive" | "send";

function formatBytesPerSec(bps: number): string {
  if (bps < 1024) return `${bps} B/s`;
  if (bps < 1024 * 1024) return `${(bps / 1024).toFixed(1)} KB/s`;
  return `${(bps / (1024 * 1024)).toFixed(2)} MB/s`;
}

function formatBytes(b: number): string {
  if (b < 1024) return `${b} B`;
  if (b < 1024 * 1024) return `${(b / 1024).toFixed(1)} KB`;
  if (b < 1024 * 1024 * 1024) return `${(b / (1024 * 1024)).toFixed(2)} MB`;
  return `${(b / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function formatEta(secs?: number | null): string {
  if (secs == null || secs <= 0) return "";
  if (secs < 60) return `${secs}s left`;
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  if (m < 60) return `${m}m ${s}s left`;
  const h = Math.floor(m / 60);
  return `${h}h ${m % 60}m left`;
}

function isHttpUrl(text?: string | null): boolean {
  if (!text) return false;
  const trimmed = text.trim();
  return /^https?:\/\/\S+$/i.test(trimmed);
}

export default function App() {
  const [tab, setTab] = useState<TabId>("lobby");
  const [transferFilter, setTransferFilter] = useState<TransferFilter>("all");
  const [snap, setSnap] = useState<AppSnapshot | null>(null);
  const [health, setHealth] = useState<LanHealthReport | null>(null);
  const [profiles, setProfiles] = useState<GameProfile[]>([]);
  const [transfers, setTransfers] = useState<FileTransferProgress[]>([]);
  const [refreshing, setRefreshing] = useState(false);
  const [sendingDrop, setSendingDrop] = useState(false);
  const [sendingText, setSendingText] = useState(false);
  const [toast, setToast] = useState<{ kind: "info" | "warn" | "ok"; text: string } | null>(null);
  const [smartAuthPrompt, setSmartAuthPrompt] = useState<BlockedAppEvent | null>(null);

  // Right-click context menu on peer row
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; peer: PeerInfo } | null>(null);

  // Forms for Game Unblocker, Profiles, Hotspot, File/Text Drop
  const [unblockExeInput, setUnblockExeInput] = useState("");
  const [newProfName, setNewProfName] = useState("");
  const [newProfExe, setNewProfExe] = useState("");
  const [newProfPorts, setNewProfPorts] = useState("27015");
  const [newProfAuth] = useState(true);

  const [hotspotSsid, setHotspotSsid] = useState("LanGuard-Direct");
  const [hotspotPass, setHotspotPass] = useState("LanGuard1234");
  const [hotspotMode, setHotspotMode] = useState<"windows_hotspot" | "offline_direct">(
    "windows_hotspot"
  );
  const [hotspotBand, setHotspotBand] = useState<"auto" | "2.4ghz" | "5ghz">("auto");

  const [dropPeerIp, setDropPeerIp] = useState("");
  const [dropFilePath, setDropFilePath] = useState("");
  const [dropIsFolder, setDropIsFolder] = useState(false);
  const [dropText, setDropText] = useState("");

  // Settings form state
  const [settingsDraft, setSettingsDraft] = useState<AppSettings>({
    device_name: "",
    receive_folder: null,
    receive_policy: "always_ask",
    duplicate_policy: "auto_rename",
    auto_sort_subfolders: true,
  });
  const [settingsInitialized, setSettingsInitialized] = useState(false);
  const [savingSettings, setSavingSettings] = useState(false);

  const notify = (text: string, kind: "info" | "warn" | "ok" = "info") => {
    setToast({ kind, text });
    window.setTimeout(() => {
      setToast((prev) => (prev?.text === text ? null : prev));
    }, 4500);
  };

  const refreshAll = async () => {
    try {
      const [s, p, t] = await Promise.all([
        api.getAppSnapshot(),
        api.getProfiles(),
        api.getTransfers(),
      ]);
      setSnap(s);
      setProfiles(p);
      setTransfers(t);
      if (!settingsInitialized && s.settings) {
        setSettingsDraft(s.settings);
        setSettingsInitialized(true);
      }
    } catch (e) {
      console.error(e);
    }
  };

  const handleManualRefresh = async () => {
    setRefreshing(true);
    try {
      const updated = await api.refreshPeers();
      setSnap(updated);
      const h = await api.runHealthCheck().catch(() => null);
      if (h) setHealth(h);
      notify(
        `Refreshed LAN (${updated.peers.length} peer${updated.peers.length === 1 ? "" : "s"} found)`,
        "ok"
      );
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      window.setTimeout(() => setRefreshing(false), 350);
    }
  };

  useEffect(() => {
    refreshAll();
    api.runHealthCheck().then(setHealth).catch(() => {});

    const timer = window.setInterval(refreshAll, 1500);
    const closeCtx = () => setCtxMenu(null);
    window.addEventListener("click", closeCtx);

    const unsubs: Array<Promise<() => void>> = [
      listen<BlockedAppEvent>("smart-auth-detected", (ev) => {
        setSmartAuthPrompt(ev.payload);
      }),
      listen<string>("failsafe-triggered", (ev) => {
        notify(ev.payload, "warn");
        refreshAll();
      }),
      listen<FileTransferProgress>("file-transfer-progress", () => {
        api.getTransfers().then(setTransfers).catch(() => {});
      }),
      listen<PendingIncomingTransfer>("incoming-transfer-request", () => {
        api.getAppSnapshot().then(setSnap).catch(() => {});
      }),
    ];

    return () => {
      window.clearInterval(timer);
      window.removeEventListener("click", closeCtx);
      unsubs.forEach((p) => p.then((u) => u()));
    };
  }, []);

  const copyText = (text: string, label: string) => {
    navigator.clipboard.writeText(text);
    notify(`Copied ${label}`, "ok");
  };

  const handleToggleDataBlock = async () => {
    if (!snap) return;
    try {
      const updated = await api.setLocalDataBlock(!snap.data_blocker_active);
      setSnap(updated);
      notify(
        updated.data_blocker_active
          ? "LAN-Only Data Blocker ENABLED (0 B Internet)."
          : "Full Internet restored.",
        updated.data_blocker_active ? "ok" : "info"
      );
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleEmergencyRestore = async () => {
    try {
      const updated = await api.emergencyRestoreInternet();
      setSnap(updated);
      notify("Emergency Restore complete: WFP rules cleared & full internet restored.", "ok");
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleFixLan = async () => {
    try {
      const msg = await api.fixLanIssues();
      notify(msg, "ok");
      const h = await api.runHealthCheck();
      setHealth(h);
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleUnblockExe = async (exePath: string) => {
    try {
      const updated = await api.unblockGameExe(exePath);
      setSnap(updated);
      setUnblockExeInput("");
      notify(`Ephemeral LAN rule added for ${exePath} (auto-cleans on exit).`, "ok");
      api.getProfiles().then(setProfiles);
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleSmartAuthPeek = async (ev: BlockedAppEvent) => {
    try {
      const updated = await api.triggerLocalAuthPeek(30, ev.app_path);
      setSnap(updated);
      notify(`Granted 30s App-Only Auth Peek to ${ev.app_name}.`, "ok");
      setSmartAuthPrompt(null);
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleAdapterChange = async (e: React.ChangeEvent<HTMLSelectElement>) => {
    const idx = Number(e.target.value);
    if (isNaN(idx)) return;
    try {
      const updated = await api.selectAdapter(idx);
      setSnap(updated);
      notify(`Switched LAN adapter to ${updated.local_ip}`, "ok");
      api.runHealthCheck().then(setHealth).catch(() => {});
    } catch (err) {
      notify(String(err), "warn");
    }
  };

  const handlePickDropFile = async () => {
    try {
      const p = await api.pickFile("Choose File to Send Over LAN", false);
      if (p) {
        setDropFilePath(p);
        setDropIsFolder(false);
      }
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handlePickDropFolder = async () => {
    try {
      const p = await api.pickFolder("Choose Game or Mod Folder to Send Over LAN");
      if (p) {
        setDropFilePath(p);
        setDropIsFolder(true);
      }
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleSendTextDrop = async () => {
    const trimmed = dropText.trim();
    if (!dropPeerIp || !trimmed) return;
    setSendingText(true);
    try {
      const peerName = snap?.peers.find((p) => p.ip === dropPeerIp)?.username || dropPeerIp;
      await api.sendText(dropPeerIp, peerName, trimmed);
      setDropText("");
      notify(`Sent text/link to ${peerName}`, "ok");
      api.getTransfers().then(setTransfers);
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      setSendingText(false);
    }
  };

  const handlePasteClipboard = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text) setDropText(text);
    } catch {
      notify("Clipboard is empty or inaccessible.", "warn");
    }
  };

  const handleCancelTransfer = async (transferId: string) => {
    try {
      await api.cancelTransfer(transferId);
      notify("Cancelling transfer...", "info");
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleClearHistory = async () => {
    try {
      const remaining = await api.clearTransferHistory();
      setTransfers(remaining);
      notify("Cleared finished transfer history.", "ok");
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleSaveSettings = async () => {
    if (!settingsDraft.device_name.trim()) {
      notify("Device name cannot be empty.", "warn");
      return;
    }
    setSavingSettings(true);
    try {
      const updated = await api.updateSettings(settingsDraft);
      setSnap(updated);
      setSettingsDraft(updated.settings);
      notify("Settings saved & applied across LAN.", "ok");
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      setSavingSettings(false);
    }
  };

  const handlePickReceiveFolder = async () => {
    try {
      const p = await api.pickFolder("Select Default Receive Folder");
      if (p) {
        setSettingsDraft((prev) => ({ ...prev, receive_folder: p }));
      }
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleResetReceiveFolder = async () => {
    try {
      const updated = await api.resetReceiveFolder();
      setSnap(updated);
      setSettingsDraft(updated.settings);
      notify("Receive folder reset to Downloads/LanGuard Drops.", "ok");
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleRespondIncoming = async (
    req: PendingIncomingTransfer,
    accept: boolean,
    trustSender = false
  ) => {
    try {
      const updated = await api.respondIncomingTransfer(req.transfer_id, accept, trustSender);
      setSnap(updated);
      if (accept) {
        setTab("files");
        setTransferFilter("receive");
        notify(
          trustSender
            ? `Accepted ${req.filename} & auto-accepting from ${req.sender_name} for 5 min.`
            : `Receiving ${req.filename} from ${req.sender_name}...`,
          "ok"
        );
      } else {
        notify(`Rejected ${req.filename} from ${req.sender_name}.`, "info");
      }
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const receivedCount = transfers.filter((t) => t.direction === "receive").length;
  const sentCount = transfers.filter((t) => t.direction === "send").length;
  const visibleTransfers =
    transferFilter === "all"
      ? transfers
      : transfers.filter((t) => t.direction === transferFilter);

  const activeIncoming = snap?.pending_incoming?.[0] ?? null;

  return (
    <div className="flex flex-col h-screen bg-surface-950 text-slate-100">
      {/* TOP BAR */}
      <header className="flex items-center justify-between px-4 py-2.5 bg-surface-900 border-b border-surface-700 gap-3">
        <div className="flex items-center gap-3">
          <div className="flex items-center justify-center w-9 h-9 rounded-lg bg-emerald-500/15 border border-emerald-500/40 shrink-0">
            <Shield className="w-5 h-5 text-emerald-400" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <span className="font-bold tracking-tight text-base text-white">LanGuard</span>
              <span className="text-[11px] px-2 py-0.5 rounded bg-surface-800 border border-surface-600 text-emerald-300 font-mono">
                {snap?.local_ip ?? "Detecting..."}
              </span>
              {snap && snap.adapters.length > 0 && (
                <select
                  value={snap.selected_adapter_index ?? ""}
                  onChange={handleAdapterChange}
                  title="Select real physical LAN adapter (Radmin/VPN adapters are deprioritized)"
                  className="text-[11px] px-2 py-0.5 rounded bg-surface-800 border border-surface-600 text-slate-200 max-w-[230px] truncate"
                >
                  {snap.adapters.map((a) => (
                    <option key={a.interface_index} value={a.interface_index}>
                      {a.is_virtual ? `[VPN/Virtual] ${a.name}` : a.name} ({a.ip})
                    </option>
                  ))}
                </select>
              )}
            </div>
            <div className="text-xs text-slate-400 flex items-center gap-2">
              <span>{snap?.username ?? "Player"}</span>
              {snap?.traffic.locked_ssid && (
                <span className="text-emerald-400 flex items-center gap-1">
                  • <Wifi className="w-3 h-3" /> SSID Guard: {snap.traffic.locked_ssid}
                </span>
              )}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <button
            onClick={handleToggleDataBlock}
            title="Toggle Windows WFP LAN-Only Data Blocker"
            className={`px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 border transition ${
              snap?.data_blocker_active
                ? "bg-emerald-500/20 border-emerald-400 text-emerald-300 shadow-[0_0_12px_rgba(16,185,129,0.25)]"
                : "bg-surface-800 border-surface-600 text-slate-300 hover:bg-surface-700"
            }`}
          >
            {snap?.data_blocker_active ? (
              <>
                <ShieldCheck className="w-4 h-4" /> Data Blocked (LAN Only)
              </>
            ) : (
              <>
                <ShieldAlert className="w-4 h-4 text-amber-400" /> Block Internet Data
              </>
            )}
          </button>

          {snap?.data_blocker_active && (
            <button
              onClick={async () => {
                const u = await api.triggerLocalAuthPeek(30, null);
                setSnap(u);
                notify("30-second Auth Peek active — auto-relocks to LAN-Only.", "info");
              }}
              className="px-2.5 py-1.5 rounded-lg bg-amber-500/15 hover:bg-amber-500/25 border border-amber-500/40 text-amber-300 text-xs font-semibold flex items-center gap-1"
            >
              <Zap className="w-3.5 h-3.5" /> 30s Peek
            </button>
          )}
        </div>
      </header>

      {/* SMART AUTH BANNER */}
      {smartAuthPrompt && (
        <div className="px-4 py-2 bg-sky-950/80 border-b border-sky-500/40 flex items-center justify-between text-xs">
          <div className="flex items-center gap-2 text-sky-200">
            <Zap className="w-4 h-4 text-sky-400 shrink-0" />
            <span>
              <strong>Smart Auth Detected:</strong>{" "}
              {smartAuthPrompt.launcher_label || smartAuthPrompt.app_name} (
              <code className="text-sky-300">{smartAuthPrompt.app_name}</code>) is running while
              internet is blocked.
            </span>
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={() => handleSmartAuthPeek(smartAuthPrompt)}
              className="px-2.5 py-1 rounded bg-sky-600 hover:bg-sky-500 text-white font-semibold"
            >
              Allow 30s App-Only Peek
            </button>
            <button
              onClick={() => setSmartAuthPrompt(null)}
              className="p-1 text-slate-400 hover:text-white"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>
      )}

      {/* MAIN BODY */}
      <div className="flex flex-1 overflow-hidden">
        {/* LEFT NAV RAIL */}
        <aside className="w-56 bg-surface-900 border-r border-surface-700 p-3 flex flex-col gap-1.5">
          {[
            { id: "lobby" as TabId, label: "Lobby & Peers", icon: Network, badge: snap?.peers.length ?? 0 },
            { id: "games" as TabId, label: "Smart Auth & Games", icon: Gamepad2, badge: snap?.blocked_apps.length ?? 0 },
            { id: "fixer" as TabId, label: "LAN Fixer & Hotspot", icon: Wrench, badge: health?.warnings.length ?? 0 },
            { id: "files" as TabId, label: "File & Game Drop", icon: HardDriveUpload, badge: transfers.length },
            { id: "settings" as TabId, label: "Settings", icon: Settings, badge: 0 },
          ].map((item) => {
            const Icon = item.icon;
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => {
                  if (item.id === "settings" && snap?.settings) {
                    setSettingsDraft(snap.settings);
                  }
                  setTab(item.id);
                }}
                className={`flex items-center justify-between px-3 py-2.5 rounded-lg text-xs font-medium transition ${
                  active
                    ? "bg-emerald-500/15 text-emerald-300 border border-emerald-500/30"
                    : "text-slate-300 hover:bg-surface-800 border border-transparent"
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <Icon className="w-4 h-4" />
                  {item.label}
                </span>
                {item.badge > 0 && (
                  <span className="px-1.5 py-0.5 rounded-full text-[10px] font-bold bg-surface-700 text-slate-300">
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}

          <div className="mt-auto pt-3 border-t border-surface-700 space-y-2">
            <button
              onClick={handleFixLan}
              className="w-full py-2 px-3 rounded-lg bg-emerald-600/20 hover:bg-emerald-600/35 border border-emerald-500/40 text-xs text-emerald-300 font-semibold flex items-center justify-center gap-1.5 transition"
            >
              <Wrench className="w-3.5 h-3.5" /> Quick Fix LAN &amp; Ping
            </button>
            <button
              onClick={handleEmergencyRestore}
              className="w-full py-2 px-3 rounded-lg bg-surface-800 hover:bg-rose-950/60 border border-surface-600 hover:border-rose-500/40 text-xs text-slate-300 hover:text-rose-300 flex items-center justify-center gap-1.5 transition"
            >
              <RefreshCw className="w-3.5 h-3.5" /> Restore Internet
            </button>
          </div>
        </aside>

        {/* CONTENT VIEWPORT */}
        <main className="flex-1 overflow-y-auto p-5">
          {/* TAB 1: LOBBY & PEERS */}
          {tab === "lobby" && (
            <div className="space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <h2 className="text-lg font-bold text-white">LAN Peers &amp; Active Game Servers</h2>
                  <p className="text-xs text-slate-400">
                    Right-click any PC or Phone to copy IPv4, Ping in CMD (bypassing Radmin/VPN), or send files/game folders over LAN.
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={handleManualRefresh}
                    disabled={refreshing}
                    className="px-3 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold flex items-center gap-1.5 transition"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${refreshing ? "animate-spin" : ""}`} />
                    Refresh
                  </button>
                  <button
                    onClick={() => copyText(snap?.local_ip ?? "", "My LAN IP")}
                    className="px-3 py-1.5 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs flex items-center gap-1.5"
                  >
                    <Copy className="w-3.5 h-3.5 text-emerald-400" /> Copy My IP ({snap?.local_ip})
                  </button>
                </div>
              </div>

              <div className="rounded-xl border border-surface-700 bg-surface-900 overflow-hidden">
                <table className="w-full text-left text-xs">
                  <thead className="bg-surface-800/80 text-slate-400 uppercase text-[10px] tracking-wider border-b border-surface-700">
                    <tr>
                      <th className="px-4 py-3">Player / Device</th>
                      <th className="px-4 py-3">LAN IPv4</th>
                      <th className="px-4 py-3">Ping / Jitter</th>
                      <th className="px-4 py-3">Data Shield</th>
                      <th className="px-4 py-3">Active LAN Games</th>
                      <th className="px-4 py-3 text-right">Actions</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-surface-800">
                    {(!snap || snap.peers.length === 0) && (
                      <tr>
                        <td colSpan={6} className="px-4 py-12 text-center text-slate-400">
                          <Radio className="w-7 h-7 mx-auto mb-2 text-emerald-500/60 animate-pulse" />
                          <div className="font-medium text-slate-300">Scanning local Wi-Fi / LAN subnet...</div>
                          <div className="text-[11px] mt-1">
                            Open LanGuard on another PC or Android phone on the same Wi-Fi/hotspot and click <strong>Refresh</strong>.
                          </div>
                        </td>
                      </tr>
                    )}
                    {snap?.peers.map((peer) => {
                      const pingColor =
                        peer.ping_ms == null
                          ? "text-slate-400"
                          : peer.ping_ms < 15
                          ? "text-emerald-400"
                          : peer.ping_ms < 45
                          ? "text-amber-400"
                          : "text-rose-400";
                      return (
                        <tr
                          key={peer.peer_id}
                          onContextMenu={(e) => {
                            e.preventDefault();
                            setCtxMenu({ x: e.clientX, y: e.clientY, peer });
                          }}
                          className="hover:bg-surface-800/60 cursor-context-menu transition"
                        >
                          <td className="px-4 py-3">
                            <div className="font-semibold text-white flex items-center gap-1.5">
                              <span className="w-2 h-2 rounded-full bg-emerald-400" />
                              {peer.username}
                            </div>
                            <div className="text-[11px] text-slate-400">{peer.hostname}</div>
                          </td>
                          <td className="px-4 py-3 font-mono text-slate-200">{peer.ip}</td>
                          <td className="px-4 py-3">
                            <div className={`font-mono font-semibold ${pingColor}`}>
                              {peer.ping_ms != null ? `${peer.ping_ms} ms` : "—"}
                            </div>
                            <div className="text-[10px] text-slate-400">
                              Jitter: {peer.jitter_ms ?? 0}ms • Loss: {peer.packet_loss_pct}%
                            </div>
                          </td>
                          <td className="px-4 py-3">
                            {peer.data_blocked ? (
                              <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-xs font-medium text-emerald-300 border border-emerald-500/30">
                                <Lock className="w-3 h-3" /> LAN-Only (0 B)
                              </span>
                            ) : (
                              <span className="inline-flex items-center gap-1 rounded-full bg-surface-800 px-2.5 py-0.5 text-xs font-medium text-slate-300 border border-surface-600">
                                <Unlock className="w-3 h-3" /> Internet Open
                              </span>
                            )}
                          </td>
                          <td className="px-4 py-3">
                            {peer.active_games.length === 0 ? (
                              <span className="text-slate-500">None detected</span>
                            ) : (
                              <div className="flex flex-wrap gap-1.5">
                                {peer.active_games.map((g, idx) => (
                                  <button
                                    key={idx}
                                    onClick={() =>
                                      copyText(`${g.ip}:${g.port}`, `${g.game_name} Server`)
                                    }
                                    className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-indigo-500/20 hover:bg-indigo-500/35 border border-indigo-400/40 text-indigo-200 text-[11px]"
                                  >
                                    <Gamepad2 className="w-3 h-3" /> {g.game_name} ({g.port})
                                  </button>
                                ))}
                              </div>
                            )}
                          </td>
                          <td className="px-4 py-3 text-right">
                            <div className="inline-flex items-center gap-1">
                              <button
                                onClick={() => copyText(peer.ip, "Peer IP")}
                                title="Copy IPv4"
                                className="p-1.5 rounded bg-surface-800 hover:bg-surface-700 text-slate-300"
                              >
                                <Copy className="w-3.5 h-3.5" />
                              </button>
                              <button
                                onClick={() => api.openPingCmd(peer.ip)}
                                title="Ping in CMD (via real LAN IP)"
                                className="p-1.5 rounded bg-surface-800 hover:bg-surface-700 text-slate-300"
                              >
                                <Terminal className="w-3.5 h-3.5" />
                              </button>
                              <button
                                onClick={() => {
                                  setDropPeerIp(peer.ip);
                                  setTab("files");
                                }}
                                title="Send File / Game Folder"
                                className="p-1.5 rounded bg-surface-800 hover:bg-surface-700 text-slate-300"
                              >
                                <Send className="w-3.5 h-3.5" />
                              </button>
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {/* TAB 2: SMART AUTH & GAMES */}
          {tab === "games" && (
            <div className="space-y-5">
              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                <div>
                  <h3 className="text-sm font-bold text-white flex items-center gap-2">
                    <ShieldCheck className="w-4 h-4 text-emerald-400" /> One-Click Ephemeral Game Firewall Unblocker
                  </h3>
                  <p className="text-xs text-slate-400 mt-0.5">
                    Adds dynamic WFP inbound + outbound LAN rules for a game&apos;s <code>.exe</code>. Automatically vanishes when LanGuard closes — zero junk left behind.
                  </p>
                </div>
                <div className="flex gap-2">
                  <input
                    value={unblockExeInput}
                    onChange={(e) => setUnblockExeInput(e.target.value)}
                    placeholder="Full path to game .exe (e.g. C:\Games\Minecraft\javaw.exe)"
                    className="flex-1 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                  />
                  <button
                    onClick={async () => {
                      const p = await api.pickFile("Choose Game Executable (.exe)", true);
                      if (p) setUnblockExeInput(p);
                    }}
                    className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 flex items-center gap-1.5"
                  >
                    <FolderOpen className="w-3.5 h-3.5 text-amber-400" /> Browse
                  </button>
                  <button
                    onClick={() => handleUnblockExe(unblockExeInput)}
                    className="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold"
                  >
                    Unblock for LAN
                  </button>
                </div>
                {snap && snap.unblocked_exes.length > 0 && (
                  <div className="flex flex-wrap gap-1.5 pt-1">
                    {snap.unblocked_exes.map((exe, i) => (
                      <span
                        key={i}
                        className="text-[11px] px-2 py-0.5 rounded bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 font-mono"
                      >
                        ✓ {exe.split("\\").pop()}
                      </span>
                    ))}
                  </div>
                )}
              </div>

              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                <div className="text-sm font-bold text-white">Per-Game Quick Profiles</div>
                <div className="grid grid-cols-2 gap-3">
                  {profiles.map((prof) => (
                    <div
                      key={prof.id}
                      className="p-3 rounded-lg bg-surface-800 border border-surface-700 flex flex-col justify-between gap-2"
                    >
                      <div className="flex items-start justify-between">
                        <div>
                          <div className="text-xs font-bold text-white">{prof.name}</div>
                          <div className="text-[11px] text-slate-400 font-mono truncate max-w-[260px]">
                            {prof.exe_path}
                          </div>
                          <div className="text-[10px] text-slate-400 mt-1">
                            Ports: {prof.lan_ports.join(", ")} •{" "}
                            {prof.needs_auth_peek ? `Auth: ${prof.auth_launcher || "Yes"}` : "Pure LAN"}
                          </div>
                        </div>
                        <button
                          onClick={async () => setProfiles(await api.deleteGameProfile(prof.id))}
                          className="text-slate-500 hover:text-rose-400 p-1"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                      <div className="flex items-center gap-2">
                        <button
                          onClick={() => handleUnblockExe(prof.exe_path)}
                          className={`flex-1 py-1.5 rounded text-xs font-semibold ${
                            prof.unblocked_in_session
                              ? "bg-emerald-500/20 text-emerald-300 border border-emerald-500/40"
                              : "bg-surface-700 hover:bg-emerald-600 text-white"
                          }`}
                        >
                          {prof.unblocked_in_session ? "✓ LAN Unblocked" : "Unblock Game LAN"}
                        </button>
                        {prof.needs_auth_peek && (
                          <button
                            onClick={async () => {
                              const u = await api.triggerLocalAuthPeek(30, prof.exe_path);
                              setSnap(u);
                              notify(`30s Auth Peek granted for ${prof.name}`, "ok");
                            }}
                            className="px-2.5 py-1.5 rounded bg-amber-500/20 hover:bg-amber-500/35 text-amber-300 text-xs font-semibold"
                          >
                            30s Auth
                          </button>
                        )}
                      </div>
                    </div>
                  ))}
                </div>

                <div className="pt-2 border-t border-surface-700 grid grid-cols-12 gap-2">
                  <input
                    value={newProfName}
                    onChange={(e) => setNewProfName(e.target.value)}
                    placeholder="Game Name"
                    className="col-span-3 px-2.5 py-1.5 rounded bg-surface-950 border border-surface-700 text-xs"
                  />
                  <div className="col-span-5 flex gap-1">
                    <input
                      value={newProfExe}
                      onChange={(e) => setNewProfExe(e.target.value)}
                      placeholder="C:\Path\To\Game.exe"
                      className="flex-1 px-2.5 py-1.5 rounded bg-surface-950 border border-surface-700 text-xs"
                    />
                    <button
                      onClick={async () => {
                        const p = await api.pickFile("Choose Game Executable (.exe)", true);
                        if (p) setNewProfExe(p);
                      }}
                      title="Browse for .exe"
                      className="px-2 py-1.5 rounded bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-300"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                    </button>
                  </div>
                  <input
                    value={newProfPorts}
                    onChange={(e) => setNewProfPorts(e.target.value)}
                    placeholder="Ports (7777,27015)"
                    className="col-span-2 px-2.5 py-1.5 rounded bg-surface-950 border border-surface-700 text-xs"
                  />
                  <button
                    onClick={async () => {
                      if (!newProfName || !newProfExe) return;
                      const ports = newProfPorts
                        .split(",")
                        .map((s) => parseInt(s.trim(), 10))
                        .filter((n) => !isNaN(n));
                      const updated = await api.saveGameProfile(
                        newProfName,
                        newProfExe,
                        ports,
                        newProfAuth,
                        "steam.exe"
                      );
                      setProfiles(updated);
                      setNewProfName("");
                      setNewProfExe("");
                      notify("Game profile saved.", "ok");
                    }}
                    className="col-span-2 py-1.5 rounded bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold flex items-center justify-center gap-1"
                  >
                    <Plus className="w-3.5 h-3.5" /> Add
                  </button>
                </div>
              </div>

              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-2">
                <div className="text-sm font-bold text-white">
                  Smart Auth &amp; Blocked Outbound Apps ({snap?.blocked_apps.length ?? 0})
                </div>
                {!snap || snap.blocked_apps.length === 0 ? (
                  <div className="text-xs text-slate-400">
                    No blocked background apps recorded yet. Turn on the Data Blocker to catch leaks &amp; launcher auth attempts.
                  </div>
                ) : (
                  <div className="space-y-1.5">
                    {snap.blocked_apps.map((b) => (
                      <div
                        key={b.id}
                        className="px-3 py-2 rounded-lg bg-surface-800 flex items-center justify-between text-xs"
                      >
                        <div>
                          <span className="font-semibold text-white">{b.app_name}</span>
                          {b.is_known_launcher && (
                            <span className="ml-2 px-1.5 py-0.5 rounded bg-sky-500/20 text-sky-300 text-[10px]">
                              {b.launcher_label}
                            </span>
                          )}
                          <div className="text-[11px] text-slate-400 font-mono">{b.app_path}</div>
                        </div>
                        <div className="flex items-center gap-2">
                          <span className="text-rose-400 font-mono text-[11px]">
                            {b.blocked_count}x blocked
                          </span>
                          <button
                            onClick={() => handleSmartAuthPeek(b)}
                            className="px-2.5 py-1 rounded bg-sky-600 hover:bg-sky-500 text-white text-[11px] font-semibold"
                          >
                            Allow 30s App-Only
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {/* TAB 3: LAN FIXER & PC HOTSPOT */}
          {tab === "fixer" && (
            <div className="space-y-5">
              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-4">
                <div className="flex items-center justify-between">
                  <div>
                    <h3 className="text-sm font-bold text-white flex items-center gap-2">
                      <Wrench className="w-4 h-4 text-emerald-400" /> Auto LAN Connection Fixer
                    </h3>
                    <p className="text-xs text-slate-400">
                      Switches Public Wi-Fi to Private, sets physical adapter Metric to 1 (bypassing Radmin/ProtonVPN/WSL), and enables temporary 2-way Ping + LAN rules. Auto-restores on exit.
                    </p>
                  </div>
                  <div className="flex gap-2">
                    <button
                      onClick={async () => {
                        setHealth(await api.runHealthCheck());
                        notify("LAN health check refreshed.", "info");
                      }}
                      className="px-3 py-1.5 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs"
                    >
                      Re-Scan
                    </button>
                    <button
                      onClick={handleFixLan}
                      className="px-3.5 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold"
                    >
                      Fix All LAN Issues
                    </button>
                  </div>
                </div>

                {health && (
                  <div className="grid grid-cols-3 gap-3 text-xs">
                    <div className="p-3 rounded-lg bg-surface-800 border border-surface-700">
                      <div className="text-slate-400 text-[11px]">Selected Physical Adapter</div>
                      <div className="font-semibold text-white mt-0.5">
                        {health.adapter?.name ?? "None"}
                      </div>
                      <div className="font-mono text-[11px] text-emerald-400">
                        {health.adapter?.ip ?? "—"}
                      </div>
                    </div>
                    <div className="p-3 rounded-lg bg-surface-800 border border-surface-700">
                      <div className="text-slate-400 text-[11px]">Network Profile</div>
                      <div
                        className={`font-semibold mt-0.5 ${
                          health.is_private_network ? "text-emerald-400" : "text-amber-400"
                        }`}
                      >
                        {health.adapter?.network_category ?? "Unknown"}
                      </div>
                      <div className="text-[11px] text-slate-400">Needs Private for 2-way Ping/LAN</div>
                    </div>
                    <div className="p-3 rounded-lg bg-surface-800 border border-surface-700">
                      <div className="text-slate-400 text-[11px]">Adapter Priority Metric</div>
                      <div
                        className={`font-semibold mt-0.5 ${
                          health.metric_optimized ? "text-emerald-400" : "text-amber-400"
                        }`}
                      >
                        Metric: {health.adapter?.interface_metric ?? "—"}
                      </div>
                      <div className="text-[11px] text-slate-400">Target: 1 (Beats Radmin/Proton/WSL)</div>
                    </div>
                  </div>
                )}

                {health && health.warnings.length > 0 && (
                  <div className="space-y-1.5">
                    {health.warnings.map((w, i) => (
                      <div
                        key={i}
                        className="px-3 py-2 rounded-lg bg-amber-500/10 border border-amber-500/30 text-amber-200 text-xs"
                      >
                        ⚠ {w}
                      </div>
                    ))}
                  </div>
                )}

                <div className="pt-3 border-t border-surface-700 flex items-center justify-between">
                  <div>
                    <div className="text-xs font-semibold text-white">LAN Broadcast Relay (Stubborn Game Fixer)</div>
                    <div className="text-[11px] text-slate-400">
                      Rebroadcasts Minecraft &amp; older LAN game discovery packets directly onto your real Wi-Fi subnet.
                    </div>
                  </div>
                  <button
                    onClick={async () => {
                      const next = !(snap?.broadcast_relay_active ?? false);
                      setSnap(await api.toggleBroadcastRelay(next));
                      notify(next ? "LAN Broadcast Relay enabled." : "LAN Broadcast Relay off.", "info");
                    }}
                    className={`px-3 py-1.5 rounded-lg text-xs font-semibold border ${
                      snap?.broadcast_relay_active
                        ? "bg-emerald-500/20 border-emerald-500/40 text-emerald-300"
                        : "bg-surface-800 border-surface-600 text-slate-300"
                    }`}
                  >
                    {snap?.broadcast_relay_active ? "Relay ON" : "Relay OFF"}
                  </button>
                </div>
              </div>

              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                <div>
                  <h3 className="text-sm font-bold text-white flex items-center gap-2">
                    <Wifi className="w-4 h-4 text-sky-400" /> Laptop PC Hotspot (2.4 GHz / 5 GHz &amp; Offline Direct)
                  </h3>
                  <p className="text-xs text-slate-400">
                    Use <strong>Windows Mobile Hotspot</strong> for standard WPA2 passwords (no WPS PIN prompt on other laptops) and 2.4/5 GHz band choice. Use <strong>Offline Wi-Fi Direct</strong> when your laptop has zero internet connection.
                  </p>
                </div>

                <div className="grid grid-cols-2 gap-3 text-xs">
                  <div className="space-y-1">
                    <label className="text-[11px] text-slate-400 font-medium">Hotspot Mode</label>
                    <select
                      value={hotspotMode}
                      onChange={(e) =>
                        setHotspotMode(e.target.value as "windows_hotspot" | "offline_direct")
                      }
                      disabled={snap?.hotspot.active}
                      className="w-full px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                    >
                      <option value="windows_hotspot">
                        Windows Mobile Hotspot (2.4 / 5 GHz, No WPS PIN)
                      </option>
                      <option value="offline_direct">
                        Offline Wi-Fi Direct AP (Zero Internet Needed)
                      </option>
                    </select>
                  </div>
                  <div className="space-y-1">
                    <label className="text-[11px] text-slate-400 font-medium">
                      Wi-Fi Frequency Band
                    </label>
                    <select
                      value={hotspotBand}
                      onChange={(e) =>
                        setHotspotBand(e.target.value as "auto" | "2.4ghz" | "5ghz")
                      }
                      disabled={snap?.hotspot.active || hotspotMode === "offline_direct"}
                      className="w-full px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white disabled:opacity-50"
                    >
                      <option value="auto">Auto (Let Wi-Fi card choose)</option>
                      <option value="2.4ghz">2.4 GHz (Best compatibility &amp; range)</option>
                      <option value="5ghz">5 GHz (Fastest LAN &amp; game transfers)</option>
                    </select>
                  </div>
                </div>

                <div className="grid grid-cols-3 gap-3">
                  <input
                    value={hotspotSsid}
                    onChange={(e) => setHotspotSsid(e.target.value)}
                    disabled={snap?.hotspot.active}
                    placeholder="Hotspot SSID"
                    className="px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                  />
                  <input
                    value={hotspotPass}
                    onChange={(e) => setHotspotPass(e.target.value)}
                    disabled={snap?.hotspot.active}
                    placeholder="WPA2 Password (8+ chars)"
                    className="px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                  />
                  {snap?.hotspot.active ? (
                    <button
                      onClick={async () => {
                        await api.stopHotspot();
                        refreshAll();
                        notify("PC Hotspot stopped.", "info");
                      }}
                      className="px-4 py-2 rounded-lg bg-rose-600 hover:bg-rose-500 text-white text-xs font-semibold"
                    >
                      Stop Hotspot
                    </button>
                  ) : (
                    <button
                      onClick={async () => {
                        try {
                          const st = await api.startHotspot(
                            hotspotSsid,
                            hotspotPass,
                            hotspotMode,
                            hotspotBand
                          );
                          refreshAll();
                          notify(st.message, "ok");
                        } catch (e) {
                          notify(String(e), "warn");
                        }
                      }}
                      className="px-4 py-2 rounded-lg bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold"
                    >
                      Start Hotspot
                    </button>
                  )}
                </div>

                {hotspotMode === "offline_direct" && (
                  <div className="px-3 py-2 rounded-lg bg-sky-950/60 border border-sky-500/30 text-sky-200 text-[11px]">
                    <strong>Laptop tip:</strong> Offline Wi-Fi Direct suppresses WPS discovery. If another Windows laptop still shows a PIN box, click <strong>&quot;Connect using a security key instead&quot;</strong> under the PIN box and type the WPA2 password.
                  </div>
                )}

                {snap?.hotspot.active && (
                  <div className="px-3 py-2 rounded-lg bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 text-xs flex items-center justify-between gap-2">
                    <span className="flex items-center gap-2">
                      <CheckCircle2 className="w-4 h-4 shrink-0" /> Broadcasting:{" "}
                      <strong>{snap.hotspot.ssid}</strong> • Password:{" "}
                      <code className="text-white">{snap.hotspot.password}</code>
                    </span>
                    <span className="text-[11px] font-mono px-2 py-0.5 rounded bg-emerald-950/80 border border-emerald-500/30">
                      {snap.hotspot.mode === "windows_hotspot" ? "Windows Hotspot" : "Offline Direct"} •{" "}
                      {snap.hotspot.band.toUpperCase()}
                    </span>
                  </div>
                )}
              </div>
            </div>
          )}

          {/* TAB 4: LAN FILE, FOLDER & CLIPBOARD DROP */}
          {tab === "files" && (
            <div className="space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <h2 className="text-lg font-bold text-white">LAN File, Folder &amp; Clipboard Drop</h2>
                  <p className="text-xs text-slate-400">
                    Stream files, whole game folders, or instant text/links directly to PCs or Android phones over LAN — 0 B internet used.
                  </p>
                </div>
                <button
                  onClick={() => api.openDropsFolder()}
                  className="px-3 py-1.5 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs flex items-center gap-1.5"
                >
                  <FolderOpen className="w-3.5 h-3.5 text-amber-400" /> Open Drops Folder
                </button>
              </div>

              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                <div className="grid grid-cols-12 gap-2">
                  <select
                    value={snap?.peers.some((p) => p.ip === dropPeerIp) ? dropPeerIp : ""}
                    onChange={(e) => {
                      if (e.target.value) setDropPeerIp(e.target.value);
                    }}
                    className="col-span-5 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-slate-200"
                  >
                    <option value="">Select discovered LAN peer...</option>
                    {snap?.peers.map((p) => (
                      <option key={p.peer_id} value={p.ip}>
                        {p.username} ({p.ip})
                      </option>
                    ))}
                  </select>
                  <input
                    value={dropPeerIp}
                    onChange={(e) => setDropPeerIp(e.target.value)}
                    placeholder="Or type Target Peer IP (e.g. 192.168.137.42)"
                    className="col-span-7 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white font-mono"
                  />
                </div>

                {/* File / Folder Row */}
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    onClick={handlePickDropFile}
                    className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 font-semibold flex items-center gap-1.5"
                  >
                    <File className="w-3.5 h-3.5 text-sky-400" /> Pick File
                  </button>
                  <button
                    onClick={handlePickDropFolder}
                    className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 font-semibold flex items-center gap-1.5"
                  >
                    <Folder className="w-3.5 h-3.5 text-amber-400" /> Pick Folder (Game)
                  </button>
                  <input
                    value={dropFilePath}
                    onChange={(e) => setDropFilePath(e.target.value)}
                    placeholder="Selected file or game folder path..."
                    className="flex-1 min-w-[220px] px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                  />
                  <button
                    disabled={sendingDrop || !dropPeerIp || !dropFilePath}
                    onClick={async () => {
                      if (!dropPeerIp || !dropFilePath) return;
                      setSendingDrop(true);
                      try {
                        const peerName =
                          snap?.peers.find((p) => p.ip === dropPeerIp)?.username || dropPeerIp;
                        await api.sendFile(dropPeerIp, peerName, dropFilePath);
                        notify(
                          dropIsFolder
                            ? "Folder transfer finished!"
                            : "File transfer finished!",
                          "ok"
                        );
                        api.getTransfers().then(setTransfers);
                      } catch (e) {
                        notify(String(e), "warn");
                      } finally {
                        setSendingDrop(false);
                      }
                    }}
                    className="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center justify-center gap-1.5"
                  >
                    <Send className="w-3.5 h-3.5" />
                    {sendingDrop ? "Sending..." : "Send Over LAN"}
                  </button>
                </div>

                {/* Text / Link Clipboard Drop Row */}
                <div className="pt-2 border-t border-surface-800 flex items-center gap-2">
                  <button
                    onClick={handlePasteClipboard}
                    title="Paste from Clipboard"
                    className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 font-semibold flex items-center gap-1.5 shrink-0"
                  >
                    <Clipboard className="w-3.5 h-3.5 text-violet-400" /> Paste
                  </button>
                  <input
                    value={dropText}
                    onChange={(e) => setDropText(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        handleSendTextDrop();
                      }
                    }}
                    placeholder="Send a link, Wi-Fi password, or text note directly to PC / Phone..."
                    className="flex-1 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                  />
                  <button
                    disabled={sendingText || !dropPeerIp || !dropText.trim()}
                    onClick={handleSendTextDrop}
                    className="px-4 py-2 rounded-lg bg-violet-600 hover:bg-violet-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-1.5 shrink-0"
                  >
                    <Link2 className="w-3.5 h-3.5" />
                    {sendingText ? "Sending..." : "Send Text / Link"}
                  </button>
                </div>
              </div>

              {/* SENT / RECEIVED / ALL TABS + CLEAR HISTORY */}
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  {(
                    [
                      { id: "all", label: `All (${transfers.length})` },
                      { id: "receive", label: `Received (${receivedCount})` },
                      { id: "send", label: `Sent (${sentCount})` },
                    ] as const
                  ).map((t) => (
                    <button
                      key={t.id}
                      onClick={() => setTransferFilter(t.id)}
                      className={`px-3 py-1.5 rounded-lg text-xs font-semibold border transition ${
                        transferFilter === t.id
                          ? "bg-emerald-500/20 border-emerald-500/50 text-emerald-300"
                          : "bg-surface-900 border-surface-700 text-slate-400 hover:text-white"
                      }`}
                    >
                      {t.label}
                    </button>
                  ))}
                </div>
                {transfers.length > 0 && (
                  <button
                    onClick={handleClearHistory}
                    className="px-3 py-1.5 rounded-lg bg-surface-900 hover:bg-surface-800 border border-surface-700 text-xs text-slate-400 hover:text-rose-300 flex items-center gap-1.5 transition"
                  >
                    <Trash2 className="w-3.5 h-3.5" /> Clear History
                  </button>
                )}
              </div>

              <div className="space-y-2">
                {visibleTransfers.length === 0 ? (
                  <div className="p-6 rounded-xl bg-surface-900 border border-surface-700 text-center text-xs text-slate-400">
                    No {transferFilter === "all" ? "" : transferFilter === "receive" ? "received " : "sent "}transfers yet.
                  </div>
                ) : (
                  visibleTransfers.map((t) => {
                    const pct =
                      t.total_bytes > 0
                        ? Math.min(100, Math.round((t.bytes_transferred / t.total_bytes) * 100))
                        : t.status === "completed"
                        ? 100
                        : 0;
                    const isRecv = t.direction === "receive";
                    const isActive =
                      t.status === "transferring" ||
                      t.status === "connecting" ||
                      t.status === "waiting_approval";
                    const statusColor =
                      t.status === "rejected" || t.status === "incomplete" || t.status === "failed"
                        ? "text-rose-400"
                        : t.status === "cancelled"
                        ? "text-amber-400"
                        : t.status === "waiting_approval"
                        ? "text-amber-300"
                        : "text-emerald-400";
                    const barColor =
                      t.status === "rejected" || t.status === "failed"
                        ? "bg-rose-500"
                        : t.status === "cancelled"
                        ? "bg-amber-500"
                        : "bg-emerald-500";
                    const etaLabel = formatEta(t.eta_secs);
                    return (
                      <div
                        key={t.transfer_id}
                        className="p-3 rounded-lg bg-surface-900 border border-surface-700 space-y-2 text-xs"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <span className="font-semibold text-white flex items-center gap-2 min-w-0">
                            <span
                              className={`px-1.5 py-0.5 rounded text-[10px] font-bold shrink-0 ${
                                isRecv
                                  ? "bg-sky-500/20 text-sky-300 border border-sky-500/30"
                                  : "bg-indigo-500/20 text-indigo-300 border border-indigo-500/30"
                              }`}
                            >
                              {isRecv ? "RECEIVED" : "SENT"}
                            </span>
                            {t.is_text && (
                              <span className="px-1.5 py-0.5 rounded bg-violet-500/20 border border-violet-500/40 text-violet-300 text-[10px] font-bold shrink-0">
                                {isHttpUrl(t.text_content) ? "LINK" : "TEXT"}
                              </span>
                            )}
                            <span className="truncate">{t.filename}</span>
                            {t.is_folder && (
                              <span className="px-1.5 py-0.5 rounded bg-amber-500/20 border border-amber-500/40 text-amber-300 text-[10px] font-mono shrink-0">
                                FOLDER • {t.files_transferred}/{t.total_files} files
                              </span>
                            )}
                          </span>
                          <div className="flex items-center gap-2 shrink-0">
                            {t.status === "transferring" && t.speed_bps > 0 && (
                              <span className="px-2 py-0.5 rounded bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 font-mono text-[11px]">
                                {formatBytesPerSec(t.speed_bps)}
                                {etaLabel ? ` • ${etaLabel}` : ""}
                              </span>
                            )}
                            {!t.is_text && (
                              <span className="text-slate-400 font-mono">
                                {formatBytes(t.bytes_transferred)} / {formatBytes(t.total_bytes)} ({pct}%)
                              </span>
                            )}
                            {isActive && (
                              <button
                                onClick={() => handleCancelTransfer(t.transfer_id)}
                                title="Cancel transfer"
                                className="px-2 py-0.5 rounded bg-rose-500/20 hover:bg-rose-500/35 border border-rose-500/40 text-rose-300 text-[11px] font-semibold flex items-center gap-1"
                              >
                                <XCircle className="w-3 h-3" /> Cancel
                              </button>
                            )}
                          </div>
                        </div>

                        {t.is_text && t.text_content ? (
                          <div className="p-2.5 rounded-lg bg-surface-950 border border-surface-800 flex items-center justify-between gap-2">
                            <span className="text-slate-200 font-mono text-[11px] break-all">
                              {t.text_content}
                            </span>
                            <div className="flex items-center gap-1.5 shrink-0">
                              <button
                                onClick={() => copyText(t.text_content!, "text")}
                                className="px-2.5 py-1 rounded bg-surface-800 hover:bg-surface-700 border border-surface-600 text-slate-200 text-[11px] font-semibold flex items-center gap-1"
                              >
                                <Copy className="w-3 h-3 text-emerald-400" /> Copy
                              </button>
                              {isHttpUrl(t.text_content) && (
                                <a
                                  href={t.text_content.trim()}
                                  target="_blank"
                                  rel="noreferrer"
                                  className="px-2.5 py-1 rounded bg-sky-600 hover:bg-sky-500 text-white text-[11px] font-semibold flex items-center gap-1"
                                >
                                  <ExternalLink className="w-3 h-3" /> Open
                                </a>
                              )}
                            </div>
                          </div>
                        ) : (
                          <div className="w-full h-1.5 rounded-full bg-surface-800 overflow-hidden">
                            <div
                              className={`h-full transition-all ${barColor}`}
                              style={{ width: `${pct}%` }}
                            />
                          </div>
                        )}

                        <div className="text-[11px] text-slate-400 flex justify-between items-center">
                          <span className="flex items-center gap-1.5">
                            <span className="text-slate-300 font-medium">
                              {isRecv ? "From:" : "To:"} {t.peer_name}
                            </span>
                            <span className="font-mono text-slate-500">({t.peer_ip})</span>
                          </span>
                          <span className={`uppercase font-semibold ${statusColor}`}>
                            {t.status.replace("_", " ")}
                          </span>
                        </div>
                      </div>
                    );
                  })
                )}
              </div>
            </div>
          )}

          {/* TAB 5: SETTINGS */}
          {tab === "settings" && (
            <div className="space-y-5 max-w-3xl">
              <div className="flex items-center justify-between">
                <div>
                  <h2 className="text-lg font-bold text-white flex items-center gap-2">
                    <Settings className="w-5 h-5 text-emerald-400" /> LanGuard Settings
                  </h2>
                  <p className="text-xs text-slate-400">
                    Customize your device name, receive folder, confirmation policy, duplicate handling, and auto-sorting.
                  </p>
                </div>
                <button
                  disabled={savingSettings}
                  onClick={handleSaveSettings}
                  className="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-1.5"
                >
                  <Save className="w-3.5 h-3.5" />
                  {savingSettings ? "Saving..." : "Save Settings"}
                </button>
              </div>

              {/* Device Identity */}
              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-2.5">
                <div>
                  <div className="text-sm font-bold text-white">Custom Device Name</div>
                  <div className="text-xs text-slate-400">
                    Shown to nearby PCs and Android phones on the LAN discovery list and sender labels.
                  </div>
                </div>
                <input
                  value={settingsDraft.device_name}
                  onChange={(e) =>
                    setSettingsDraft((prev) => ({ ...prev, device_name: e.target.value }))
                  }
                  placeholder="e.g. Tammam's Laptop"
                  className="w-full px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                />
              </div>

              {/* Receive Folder */}
              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                <div>
                  <div className="text-sm font-bold text-white">Default Receive Folder</div>
                  <div className="text-xs text-slate-400">
                    Where incoming files and game folders are saved. Persisted permanently across restarts.
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <input
                    value={settingsDraft.receive_folder ?? snap?.effective_drops_folder ?? ""}
                    readOnly
                    className="flex-1 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-emerald-300 font-mono"
                  />
                  <button
                    onClick={handlePickReceiveFolder}
                    className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 font-semibold flex items-center gap-1.5 shrink-0"
                  >
                    <FolderOpen className="w-3.5 h-3.5 text-amber-400" /> Change Folder
                  </button>
                  <button
                    onClick={handleResetReceiveFolder}
                    title="Reset to Downloads/LanGuard Drops"
                    className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-300 flex items-center gap-1.5 shrink-0"
                  >
                    <RotateCcw className="w-3.5 h-3.5" /> Reset
                  </button>
                </div>
              </div>

              {/* Receive Policy */}
              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                <div>
                  <div className="text-sm font-bold text-white">Incoming Transfer Policy</div>
                  <div className="text-xs text-slate-400">
                    Control whether incoming files ask for confirmation before downloading.
                  </div>
                </div>
                <div className="grid grid-cols-3 gap-2.5 text-xs">
                  {[
                    {
                      id: "always_ask",
                      title: "Always Ask",
                      desc: "Show Allow / Reject dialog for every incoming drop.",
                    },
                    {
                      id: "auto_trusted",
                      title: "Auto-Accept Trusted",
                      desc: "Auto-accept from 5-min trusted senders; ask others.",
                    },
                    {
                      id: "auto_all",
                      title: "Auto-Accept All",
                      desc: "Accept all LAN transfers immediately without prompting.",
                    },
                  ].map((opt) => {
                    const active = settingsDraft.receive_policy === opt.id;
                    return (
                      <button
                        key={opt.id}
                        onClick={() =>
                          setSettingsDraft((prev) => ({ ...prev, receive_policy: opt.id }))
                        }
                        className={`p-3 rounded-lg text-left border transition ${
                          active
                            ? "bg-emerald-500/15 border-emerald-500/50 text-white"
                            : "bg-surface-950 border-surface-700 text-slate-300 hover:border-surface-600"
                        }`}
                      >
                        <div className="font-semibold flex items-center justify-between">
                          <span>{opt.title}</span>
                          {active && <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" />}
                        </div>
                        <div className="text-[11px] text-slate-400 mt-1">{opt.desc}</div>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Duplicate Handling + Auto-Sort */}
              <div className="grid grid-cols-2 gap-4">
                <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                  <div>
                    <div className="text-sm font-bold text-white">Duplicate Files</div>
                    <div className="text-xs text-slate-400">
                      What to do if a received file already exists in the folder.
                    </div>
                  </div>
                  <div className="space-y-2 text-xs">
                    {[
                      { id: "auto_rename", title: "Auto-Rename", desc: "Save as file (1).mp4" },
                      { id: "overwrite", title: "Overwrite", desc: "Replace the existing file" },
                    ].map((opt) => {
                      const active = settingsDraft.duplicate_policy === opt.id;
                      return (
                        <button
                          key={opt.id}
                          onClick={() =>
                            setSettingsDraft((prev) => ({ ...prev, duplicate_policy: opt.id }))
                          }
                          className={`w-full p-2.5 rounded-lg text-left border flex items-center justify-between transition ${
                            active
                              ? "bg-emerald-500/15 border-emerald-500/50 text-white"
                              : "bg-surface-950 border-surface-700 text-slate-300"
                          }`}
                        >
                          <div>
                            <div className="font-semibold">{opt.title}</div>
                            <div className="text-[11px] text-slate-400">{opt.desc}</div>
                          </div>
                          {active && <CheckCircle2 className="w-4 h-4 text-emerald-400" />}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 flex flex-col justify-between space-y-3">
                  <div>
                    <div className="text-sm font-bold text-white">Auto-Sort into Subfolders</div>
                    <div className="text-xs text-slate-400 mt-1">
                      Automatically organize received single files into{" "}
                      <code className="text-emerald-300">Images/</code>,{" "}
                      <code className="text-sky-300">Videos/</code>,{" "}
                      <code className="text-violet-300">APKs/</code>, and{" "}
                      <code className="text-slate-300">Files/</code>. Whole transferred folders always stay intact.
                    </div>
                  </div>
                  <button
                    onClick={() =>
                      setSettingsDraft((prev) => ({
                        ...prev,
                        auto_sort_subfolders: !prev.auto_sort_subfolders,
                      }))
                    }
                    className={`w-full py-2.5 px-3 rounded-lg text-xs font-semibold border transition flex items-center justify-between ${
                      settingsDraft.auto_sort_subfolders
                        ? "bg-emerald-500/20 border-emerald-500/50 text-emerald-300"
                        : "bg-surface-950 border-surface-700 text-slate-400"
                    }`}
                  >
                    <span>
                      {settingsDraft.auto_sort_subfolders ? "Auto-Sort Enabled (ON)" : "Auto-Sort Disabled (OFF)"}
                    </span>
                    <span
                      className={`px-2 py-0.5 rounded-full text-[10px] font-bold ${
                        settingsDraft.auto_sort_subfolders
                          ? "bg-emerald-500 text-surface-950"
                          : "bg-surface-700 text-slate-300"
                      }`}
                    >
                      {settingsDraft.auto_sort_subfolders ? "ON" : "OFF"}
                    </span>
                  </button>
                </div>
              </div>
            </div>
          )}
        </main>
      </div>

      {/* BOTTOM LIVE DATA-SAVED BAR */}
      <footer className="px-4 py-2 bg-surface-900 border-t border-surface-700 flex items-center justify-between text-[11px] text-slate-300">
        <div className="flex items-center gap-4">
          <span className="flex items-center gap-1.5 font-mono">
            <Activity className="w-3.5 h-3.5 text-emerald-400" />
            LAN: <strong className="text-white">{formatBytesPerSec(snap?.traffic.lan_bytes_per_sec ?? 0)}</strong>
          </span>
          <span className="font-mono">
            Internet:{" "}
            <strong className={snap?.data_blocker_active ? "text-emerald-400" : "text-amber-400"}>
              {snap?.data_blocker_active
                ? "0 B (Protected)"
                : formatBytesPerSec(snap?.traffic.internet_bytes_per_sec ?? 0)}
            </strong>
          </span>
          <span className="font-mono">
            Blocked Leaks:{" "}
            <strong className="text-rose-400">{snap?.traffic.total_blocked_attempts ?? 0}</strong>
          </span>
        </div>
        <div className="flex items-center gap-3 text-slate-400">
          <span className="text-emerald-400">● Dead-Man&apos;s Switch: Armed (Dynamic WFP + SSID Guard)</span>
          <span>v1.4.0</span>
        </div>
      </footer>

      {/* INCOMING TRANSFER CONFIRMATION MODAL (ALLOW / REJECT) */}
      {activeIncoming && (
        <div className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-4">
          <div className="w-full max-w-md rounded-2xl bg-surface-900 border border-emerald-500/40 shadow-2xl p-5 space-y-4">
            <div className="flex items-center gap-3">
              <div className="w-10 h-10 rounded-xl bg-emerald-500/15 border border-emerald-500/40 flex items-center justify-center shrink-0">
                {activeIncoming.is_folder ? (
                  <Folder className="w-5 h-5 text-amber-400" />
                ) : (
                  <HardDriveUpload className="w-5 h-5 text-emerald-400" />
                )}
              </div>
              <div>
                <h3 className="text-sm font-bold text-white">Incoming LAN Transfer</h3>
                <p className="text-xs text-slate-400">
                  <strong className="text-emerald-300">{activeIncoming.sender_name}</strong>{" "}
                  <span className="font-mono text-slate-500">({activeIncoming.sender_ip})</span> wants to send you:
                </p>
              </div>
            </div>

            <div className="p-3 rounded-xl bg-surface-950 border border-surface-700 space-y-1">
              <div className="text-sm font-semibold text-white break-all">
                {activeIncoming.filename}
              </div>
              <div className="text-xs text-slate-400 font-mono">
                {formatBytes(activeIncoming.total_bytes)}
                {activeIncoming.is_folder ? ` • Folder (${activeIncoming.file_count} files)` : " • File"}
              </div>
            </div>

            <div className="flex items-center justify-end gap-2">
              <button
                onClick={() => handleRespondIncoming(activeIncoming, false, false)}
                className="px-3.5 py-2 rounded-lg bg-rose-600/20 hover:bg-rose-600/35 border border-rose-500/40 text-rose-300 text-xs font-semibold"
              >
                Reject
              </button>
              <button
                onClick={() => handleRespondIncoming(activeIncoming, true, true)}
                className="px-3.5 py-2 rounded-lg bg-sky-600/20 hover:bg-sky-600/35 border border-sky-500/40 text-sky-300 text-xs font-semibold"
              >
                Allow &amp; Trust 5 min
              </button>
              <button
                onClick={() => handleRespondIncoming(activeIncoming, true, false)}
                className="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold"
              >
                Allow
              </button>
            </div>
          </div>
        </div>
      )}

      {/* RIGHT-CLICK CONTEXT MENU */}
      {ctxMenu && (
        <div
          style={{ top: ctxMenu.y, left: ctxMenu.x }}
          className="fixed z-50 w-52 rounded-lg bg-surface-800 border border-surface-600 shadow-2xl py-1 text-xs"
        >
          <div className="px-3 py-1.5 text-[10px] uppercase tracking-wider text-slate-400 border-b border-surface-700">
            {ctxMenu.peer.username} ({ctxMenu.peer.ip})
          </div>
          <button
            onClick={() => copyText(ctxMenu.peer.ip, "IPv4")}
            className="w-full px-3 py-2 text-left hover:bg-surface-700 flex items-center gap-2"
          >
            <Copy className="w-3.5 h-3.5 text-emerald-400" /> Copy IP Address
          </button>
          <button
            onClick={() => api.openPingCmd(ctxMenu.peer.ip)}
            className="w-full px-3 py-2 text-left hover:bg-surface-700 flex items-center gap-2"
          >
            <Terminal className="w-3.5 h-3.5 text-sky-400" /> Ping in CMD (ping -t)
          </button>
          <button
            onClick={() => {
              setDropPeerIp(ctxMenu.peer.ip);
              setTab("files");
            }}
            className="w-full px-3 py-2 text-left hover:bg-surface-700 flex items-center gap-2"
          >
            <Send className="w-3.5 h-3.5 text-indigo-400" /> Send File / Game Folder
          </button>
        </div>
      )}

      {/* TOAST */}
      {toast && (
        <div
          className={`fixed bottom-11 right-4 z-50 px-4 py-2.5 rounded-lg border text-xs font-medium shadow-xl ${
            toast.kind === "ok"
              ? "bg-emerald-950/95 border-emerald-500/50 text-emerald-200"
              : toast.kind === "warn"
              ? "bg-amber-950/95 border-amber-500/50 text-amber-200"
              : "bg-surface-800 border-surface-600 text-slate-200"
          }`}
        >
          {toast.text}
        </div>
      )}
    </div>
  );
}
