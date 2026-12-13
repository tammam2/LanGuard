import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  CheckCircle2,
  Copy,
  Crown,
  FolderOpen,
  Gamepad2,
  HardDriveUpload,
  Lock,
  Network,
  Plus,
  Radio,
  RefreshCw,
  Send,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  Trash2,
  Unlock,
  Users,
  Wifi,
  Wrench,
  X,
  Zap,
} from "lucide-react";
import { api } from "./api";
import type {
  AccessRequest,
  BlockedAppEvent,
  FileTransferProgress,
  GameProfile,
  LanHealthReport,
  PeerInfo,
  RoomSnapshot,
} from "./types";

type TabId = "lobby" | "admin" | "games" | "fixer" | "files";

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

function policyBadge(policy: PeerInfo["policy"]) {
  switch (policy.mode) {
    case "block_all":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-xs font-medium text-emerald-300 border border-emerald-500/30">
          <Lock className="w-3 h-3" /> LAN-Only (0 B)
        </span>
      );
    case "timed_peek":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2.5 py-0.5 text-xs font-medium text-amber-300 border border-amber-500/30">
          <Zap className="w-3 h-3" /> Timed Peek
        </span>
      );
    case "app_whitelist":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-sky-500/15 px-2.5 py-0.5 text-xs font-medium text-sky-300 border border-sky-500/30">
          <ShieldCheck className="w-3 h-3" /> App-Only ({policy.apps.length})
        </span>
      );
    case "full_internet":
      return (
        <span className="inline-flex items-center gap-1 rounded-full bg-rose-500/15 px-2.5 py-0.5 text-xs font-medium text-rose-300 border border-rose-500/30">
          <Unlock className="w-3 h-3" /> Full Internet
        </span>
      );
  }
}

export default function App() {
  const [tab, setTab] = useState<TabId>("lobby");
  const [snap, setSnap] = useState<RoomSnapshot | null>(null);
  const [health, setHealth] = useState<LanHealthReport | null>(null);
  const [profiles, setProfiles] = useState<GameProfile[]>([]);
  const [transfers, setTransfers] = useState<FileTransferProgress[]>([]);
  const [toast, setToast] = useState<{ kind: "info" | "warn" | "ok"; text: string } | null>(null);
  const [smartAuthPrompt, setSmartAuthPrompt] = useState<BlockedAppEvent | null>(null);

  // Modals / Forms
  const [showHostModal, setShowHostModal] = useState(false);
  const [showJoinModal, setShowJoinModal] = useState(false);
  const [roomNameInput, setRoomNameInput] = useState("LanGuard Arena");
  const [pinInput, setPinInput] = useState("4829");
  const [blockHostOnStart, setBlockHostOnStart] = useState(true);
  const [joinHostIp, setJoinHostIp] = useState("");
  const [joinPin, setJoinPin] = useState("");

  // Right-click context menu on peer row
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; peer: PeerInfo } | null>(null);

  // Forms for Game Unblocker, Profiles, Hotspot, File Drop, Client Request
  const [unblockExeInput, setUnblockExeInput] = useState("");
  const [newProfName, setNewProfName] = useState("");
  const [newProfExe, setNewProfExe] = useState("");
  const [newProfPorts, setNewProfPorts] = useState("27015");
  const [newProfAuth, setNewProfAuth] = useState(true);

  const [hotspotSsid, setHotspotSsid] = useState("LanGuard-Direct");
  const [hotspotPass, setHotspotPass] = useState("LanGuard1234");

  const [dropPeerIp, setDropPeerIp] = useState("");
  const [dropFilePath, setDropFilePath] = useState("");

  const [reqAppPath, setReqAppPath] = useState("");
  const [reqDuration, setReqDuration] = useState(60);
  const [reqReason, setReqReason] = useState("Game launcher authentication");

  const notify = (text: string, kind: "info" | "warn" | "ok" = "info") => {
    setToast({ kind, text });
    window.setTimeout(() => {
      setToast((prev) => (prev?.text === text ? null : prev));
    }, 4500);
  };

  const refreshAll = async () => {
    try {
      const [s, p, t] = await Promise.all([
        api.getRoomSnapshot(),
        api.getProfiles(),
        api.getTransfers(),
      ]);
      setSnap(s);
      setProfiles(p);
      setTransfers(t);
    } catch (e) {
      console.error(e);
    }
  };

  useEffect(() => {
    refreshAll();
    api.runHealthCheck().then(setHealth).catch(() => {});

    const timer = window.setInterval(refreshAll, 2000);
    const closeCtx = () => setCtxMenu(null);
    window.addEventListener("click", closeCtx);

    const unsubs: Array<Promise<() => void>> = [
      listen<BlockedAppEvent>("smart-auth-detected", (ev) => {
        setSmartAuthPrompt(ev.payload);
      }),
      listen<AccessRequest>("host-access-request", (ev) => {
        notify(
          `${ev.payload.username} requested ${ev.payload.duration_secs}s access (${ev.payload.app_name || "Internet"})`,
          "warn"
        );
        refreshAll();
      }),
      listen<string>("failsafe-triggered", (ev) => {
        notify(ev.payload, "warn");
        refreshAll();
      }),
      listen<{ approved: boolean; note: string }>("access-decision", (ev) => {
        notify(ev.payload.note, ev.payload.approved ? "ok" : "warn");
        refreshAll();
      }),
      listen<string>("room-kicked", (ev) => {
        notify(`Removed from room: ${ev.payload}`, "warn");
        refreshAll();
      }),
      listen<FileTransferProgress>("file-transfer-progress", () => {
        api.getTransfers().then(setTransfers).catch(() => {});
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
    notify(`Copied ${label}: ${text}`, "ok");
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

  const handleStartHost = async () => {
    try {
      const updated = await api.startHostRoom(roomNameInput, pinInput, blockHostOnStart);
      setSnap(updated);
      setShowHostModal(false);
      notify(`Hosting '${updated.room_name}' (PIN: ${updated.room_pin})`, "ok");
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleJoinRoom = async () => {
    try {
      const updated = await api.joinRoom(joinHostIp, joinPin);
      setSnap(updated);
      setShowJoinModal(false);
      notify(`Joined '${updated.room_name}' — LAN-Only protection active.`, "ok");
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

  const handleSmartAuthAction = async (ev: BlockedAppEvent) => {
    if (!snap) return;
    try {
      if (snap.role === "client") {
        await api.clientRequestAccess(
          ev.app_name,
          ev.app_path,
          30,
          15,
          `Smart Auth detected ${ev.launcher_label || ev.app_name}`
        );
        notify(`Requested 30s App-Only Auth Peek for ${ev.app_name} from Host.`, "ok");
      } else {
        const updated = await api.triggerLocalAuthPeek(30, ev.app_path);
        setSnap(updated);
        notify(`Granted 30s App-Only Auth Peek to ${ev.app_name}.`, "ok");
      }
      setSmartAuthPrompt(null);
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const pendingCount = snap?.pending_requests.length ?? 0;

  return (
    <div className="flex flex-col h-screen bg-surface-950 text-slate-100">
      {/* TOP BAR */}
      <header className="flex items-center justify-between px-4 py-2.5 bg-surface-900 border-b border-surface-700">
        <div className="flex items-center gap-3">
          <div className="flex items-center justify-center w-9 h-9 rounded-lg bg-emerald-500/15 border border-emerald-500/40">
            <Shield className="w-5 h-5 text-emerald-400" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <span className="font-bold tracking-tight text-base text-white">LanGuard</span>
              <span className="text-[11px] px-2 py-0.5 rounded bg-surface-800 border border-surface-600 text-slate-300 font-mono">
                {snap?.local_ip ?? "Detecting..."}
              </span>
              {snap?.role === "host" && (
                <span className="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded bg-amber-500/15 border border-amber-500/40 text-amber-300 font-semibold">
                  <Crown className="w-3 h-3" /> HOST • PIN {snap.room_pin}
                </span>
              )}
              {snap?.role === "client" && (
                <span className="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded bg-sky-500/15 border border-sky-500/40 text-sky-300 font-semibold">
                  JOINED • {snap.room_name}
                </span>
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

        <div className="flex items-center gap-2">
          {snap?.role === "standalone" ? (
            <>
              <button
                onClick={() => setShowHostModal(true)}
                className="px-3 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold flex items-center gap-1.5 transition"
              >
                <Crown className="w-3.5 h-3.5" /> Host Room
              </button>
              <button
                onClick={() => setShowJoinModal(true)}
                className="px-3 py-1.5 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-slate-200 text-xs font-semibold flex items-center gap-1.5 transition"
              >
                <Users className="w-3.5 h-3.5" /> Join Room
              </button>
            </>
          ) : (
            <button
              onClick={handleEmergencyRestore}
              className="px-3 py-1.5 rounded-lg bg-rose-600/20 hover:bg-rose-600/35 border border-rose-500/40 text-rose-300 text-xs font-semibold flex items-center gap-1.5 transition"
            >
              <X className="w-3.5 h-3.5" /> Leave Room
            </button>
          )}

          {/* Master Data Blocker Toggle */}
          <button
            onClick={handleToggleDataBlock}
            disabled={snap?.role === "client"}
            title={
              snap?.role === "client"
                ? "Managed by Host (use Leave Room for emergency restore)"
                : "Toggle Windows WFP LAN-Only Data Blocker"
            }
            className={`px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 border transition ${
              snap?.data_blocker_active
                ? "bg-emerald-500/20 border-emerald-400 text-emerald-300 shadow-[0_0_12px_rgba(16,185,129,0.25)]"
                : "bg-surface-800 border-surface-600 text-slate-300 hover:bg-surface-700"
            } ${snap?.role === "client" ? "opacity-70 cursor-not-allowed" : ""}`}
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

          {/* 30s Auth Peek */}
          {snap?.data_blocker_active && snap.role !== "client" && (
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
              onClick={() => handleSmartAuthAction(smartAuthPrompt)}
              className="px-2.5 py-1 rounded bg-sky-600 hover:bg-sky-500 text-white font-semibold"
            >
              {snap?.role === "client"
                ? "Request 30s App-Only Peek"
                : "Allow 30s App-Only Peek"}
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
            { id: "admin" as TabId, label: "Host Admin & Requests", icon: Crown, badge: pendingCount },
            { id: "games" as TabId, label: "Smart Auth & Games", icon: Gamepad2, badge: snap?.blocked_apps.length ?? 0 },
            { id: "fixer" as TabId, label: "LAN Fixer & Hotspot", icon: Wrench, badge: health?.warnings.length ?? 0 },
            { id: "files" as TabId, label: "File & Mod Drop", icon: HardDriveUpload, badge: transfers.length },
          ].map((item) => {
            const Icon = item.icon;
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setTab(item.id)}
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
                  <span
                    className={`px-1.5 py-0.5 rounded-full text-[10px] font-bold ${
                      item.id === "admin" && pendingCount > 0
                        ? "bg-amber-500 text-black"
                        : "bg-surface-700 text-slate-300"
                    }`}
                  >
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}

          <div className="mt-auto pt-3 border-t border-surface-700 space-y-2">
            <button
              onClick={handleEmergencyRestore}
              className="w-full py-2 px-3 rounded-lg bg-surface-800 hover:bg-rose-950/60 border border-surface-600 hover:border-rose-500/40 text-xs text-slate-300 hover:text-rose-300 flex items-center justify-center gap-1.5 transition"
            >
              <RefreshCw className="w-3.5 h-3.5" /> Emergency Restore Net
            </button>
          </div>
        </aside>

        {/* CONTENT VIEWPORT */}
        <main className="flex-1 overflow-y-auto p-5">
          {/* TAB 1: LOBBY & PEERS (RADMIN STYLE) */}
          {tab === "lobby" && (
            <div className="space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <h2 className="text-lg font-bold text-white">LAN Peers & Active Game Servers</h2>
                  <p className="text-xs text-slate-400">
                    Right-click any PC to copy IPv4, Ping in CMD, send mods, or manage internet access.
                  </p>
                </div>
                <button
                  onClick={() => copyText(snap?.local_ip ?? "", "My IPv4")}
                  className="px-3 py-1.5 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs flex items-center gap-1.5"
                >
                  <Copy className="w-3.5 h-3.5 text-emerald-400" /> Copy My IP ({snap?.local_ip})
                </button>
              </div>

              <div className="rounded-xl border border-surface-700 bg-surface-900 overflow-hidden">
                <table className="w-full text-left text-xs">
                  <thead className="bg-surface-800/80 text-slate-400 uppercase text-[10px] tracking-wider border-b border-surface-700">
                    <tr>
                      <th className="px-4 py-3">Player / PC</th>
                      <th className="px-4 py-3">LAN IPv4</th>
                      <th className="px-4 py-3">Ping / Jitter</th>
                      <th className="px-4 py-3">Internet Policy</th>
                      <th className="px-4 py-3">Active LAN Games</th>
                      <th className="px-4 py-3 text-right">Quick Actions</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-surface-800">
                    {(!snap || snap.peers.length === 0) && (
                      <tr>
                        <td colSpan={6} className="px-4 py-12 text-center text-slate-400">
                          <Radio className="w-7 h-7 mx-auto mb-2 text-emerald-500/60 animate-pulse" />
                          <div className="font-medium text-slate-300">Scanning local hotspot / LAN...</div>
                          <div className="text-[11px] mt-1">
                            Open LanGuard on another PC on the same Wi-Fi hotspot or router and it will appear here automatically.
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
                              {peer.role === "host" && (
                                <Crown className="w-3.5 h-3.5 text-amber-400" />
                              )}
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
                          <td className="px-4 py-3">{policyBadge(peer.policy)}</td>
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
                                title="Ping in CMD"
                                className="p-1.5 rounded bg-surface-800 hover:bg-surface-700 text-slate-300"
                              >
                                <Terminal className="w-3.5 h-3.5" />
                              </button>
                              <button
                                onClick={() => {
                                  setDropPeerIp(peer.ip);
                                  setTab("files");
                                }}
                                title="Send File / Mod"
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

          {/* TAB 2: HOST ADMIN & CLIENT REQUESTS */}
          {tab === "admin" && (
            <div className="space-y-5">
              <div>
                <h2 className="text-lg font-bold text-white">Host Network Control & Access Requests</h2>
                <p className="text-xs text-slate-400">
                  Hosts control every joined PC&apos;s internet access in real time. Joined PCs can request temporary app-only or timed internet peeks.
                </p>
              </div>

              {/* Client Request Form */}
              {snap?.role === "client" && (
                <div className="p-4 rounded-xl bg-surface-900 border border-sky-500/30 space-y-3">
                  <div className="text-sm font-semibold text-sky-300">
                    Request Internet / App Access from Host
                  </div>
                  <div className="grid grid-cols-3 gap-3">
                    <input
                      value={reqAppPath}
                      onChange={(e) => setReqAppPath(e.target.value)}
                      placeholder="Optional .exe path (e.g. C:\Program Files (x86)\Steam\steam.exe)"
                      className="col-span-2 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                    />
                    <input
                      type="number"
                      value={reqDuration}
                      onChange={(e) => setReqDuration(Number(e.target.value))}
                      className="px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                      placeholder="Seconds (e.g. 60)"
                    />
                  </div>
                  <div className="flex gap-3">
                    <input
                      value={reqReason}
                      onChange={(e) => setReqReason(e.target.value)}
                      placeholder="Reason (e.g. Steam login check)"
                      className="flex-1 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                    />
                    <button
                      onClick={async () => {
                        try {
                          const appName = reqAppPath
                            ? reqAppPath.split("\\").pop() || reqAppPath
                            : null;
                          await api.clientRequestAccess(
                            appName,
                            reqAppPath || null,
                            reqDuration,
                            20,
                            reqReason
                          );
                          notify("Access request sent to Host!", "ok");
                        } catch (e) {
                          notify(String(e), "warn");
                        }
                      }}
                      className="px-4 py-2 rounded-lg bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold"
                    >
                      Send Request
                    </button>
                  </div>
                </div>
              )}

              {/* Host Pending Requests Queue */}
              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                <div className="text-sm font-semibold text-white flex items-center gap-2">
                  <Zap className="w-4 h-4 text-amber-400" /> Pending Access Requests ({pendingCount})
                </div>
                {pendingCount === 0 ? (
                  <div className="text-xs text-slate-400 py-4">
                    No pending access requests. When a joined player needs Steam or temporary internet, their request appears here.
                  </div>
                ) : (
                  <div className="space-y-2">
                    {snap?.pending_requests.map((r) => (
                      <div
                        key={r.id}
                        className="p-3 rounded-lg bg-surface-800 border border-amber-500/30 flex items-center justify-between gap-3"
                      >
                        <div className="text-xs">
                          <div className="font-semibold text-white">
                            {r.username} ({r.peer_ip}) —{" "}
                            <span className="text-amber-300">
                              {r.app_name || "Full Internet Peek"} ({r.duration_secs}s)
                            </span>
                          </div>
                          <div className="text-slate-400 mt-0.5">{r.reason}</div>
                        </div>
                        <div className="flex items-center gap-1.5">
                          {r.app_path && (
                            <button
                              onClick={async () => {
                                const u = await api.hostRespondRequest(
                                  r.id,
                                  true,
                                  true,
                                  r.duration_secs,
                                  r.max_mb ?? undefined
                                );
                                setSnap(u);
                                notify(`Approved App-Only peek for ${r.username}`, "ok");
                              }}
                              className="px-2.5 py-1.5 rounded bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold"
                            >
                              Approve App Only
                            </button>
                          )}
                          <button
                            onClick={async () => {
                              const u = await api.hostRespondRequest(
                                r.id,
                                true,
                                false,
                                r.duration_secs,
                                r.max_mb ?? undefined
                              );
                              setSnap(u);
                              notify(`Approved ${r.duration_secs}s peek for ${r.username}`, "ok");
                            }}
                            className="px-2.5 py-1.5 rounded bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold"
                          >
                            Approve {r.duration_secs}s
                          </button>
                          <button
                            onClick={async () => {
                              const u = await api.hostRespondRequest(r.id, false, false, 0);
                              setSnap(u);
                              notify(`Denied request from ${r.username}`, "info");
                            }}
                            className="px-2.5 py-1.5 rounded bg-rose-600/25 hover:bg-rose-600/40 text-rose-300 text-xs font-semibold"
                          >
                            Deny
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              {/* Host Per-PC Policy Matrix */}
              {snap?.role === "host" && (
                <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                  <div className="text-sm font-semibold text-white">Connected Room PCs (Admin Override)</div>
                  {snap.peers.filter((p) => p.connected_to_host).length === 0 ? (
                    <div className="text-xs text-slate-400">
                      Share your IP (<code className="text-emerald-300">{snap.local_ip}</code>) and PIN (
                      <code className="text-amber-300">{snap.room_pin}</code>) with friends so they can join.
                    </div>
                  ) : (
                    <div className="space-y-2">
                      {snap.peers
                        .filter((p) => p.connected_to_host)
                        .map((peer) => (
                          <div
                            key={peer.peer_id}
                            className="p-3 rounded-lg bg-surface-800 flex items-center justify-between"
                          >
                            <div>
                              <div className="text-xs font-semibold text-white">
                                {peer.username} <span className="text-slate-400 font-mono">({peer.ip})</span>
                              </div>
                              <div className="mt-1">{policyBadge(peer.policy)}</div>
                            </div>
                            <div className="flex items-center gap-1.5 text-xs">
                              <button
                                onClick={async () => {
                                  setSnap(await api.hostSetPeerPolicy(peer.peer_id, "block_all"));
                                  notify(`Blocked internet for ${peer.username}`, "ok");
                                }}
                                className="px-2.5 py-1 rounded bg-emerald-600/20 hover:bg-emerald-600/35 border border-emerald-500/40 text-emerald-300"
                              >
                                Block All
                              </button>
                              <button
                                onClick={async () => {
                                  setSnap(await api.hostSetPeerPolicy(peer.peer_id, "timed_peek", 60));
                                  notify(`Granted 60s peek to ${peer.username}`, "info");
                                }}
                                className="px-2.5 py-1 rounded bg-amber-500/20 hover:bg-amber-500/35 border border-amber-500/40 text-amber-300"
                              >
                                60s Peek
                              </button>
                              <button
                                onClick={async () => {
                                  setSnap(await api.hostSetPeerPolicy(peer.peer_id, "full_internet"));
                                  notify(`Granted Full Internet to ${peer.username}`, "warn");
                                }}
                                className="px-2.5 py-1 rounded bg-surface-700 hover:bg-surface-600 text-slate-200"
                              >
                                Full Net
                              </button>
                              <button
                                onClick={async () => {
                                  setSnap(await api.hostKickPeer(peer.peer_id));
                                  notify(`Kicked ${peer.username}`, "info");
                                }}
                                className="px-2 py-1 rounded bg-rose-600/20 hover:bg-rose-600/40 text-rose-300"
                              >
                                Kick
                              </button>
                            </div>
                          </div>
                        ))}
                    </div>
                  )}
                </div>
              )}
            </div>
          )}

          {/* TAB 3: SMART AUTH, EPHEMERAL GAME UNBLOCKER & PROFILES */}
          {tab === "games" && (
            <div className="space-y-5">
              {/* One-Click Ephemeral Game Firewall Unblocker */}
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

              {/* Per-Game Quick Profiles */}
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

                {/* Add New Profile */}
                <div className="pt-2 border-t border-surface-700 grid grid-cols-12 gap-2">
                  <input
                    value={newProfName}
                    onChange={(e) => setNewProfName(e.target.value)}
                    placeholder="Game Name"
                    className="col-span-3 px-2.5 py-1.5 rounded bg-surface-950 border border-surface-700 text-xs"
                  />
                  <input
                    value={newProfExe}
                    onChange={(e) => setNewProfExe(e.target.value)}
                    placeholder="C:\Path\To\Game.exe"
                    className="col-span-5 px-2.5 py-1.5 rounded bg-surface-950 border border-surface-700 text-xs"
                  />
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

              {/* Live Blocked Apps Feed */}
              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-2">
                <div className="text-sm font-bold text-white">
                  Smart Auth & Blocked Outbound Apps ({snap?.blocked_apps.length ?? 0})
                </div>
                {(!snap || snap.blocked_apps.length === 0) ? (
                  <div className="text-xs text-slate-400">
                    No blocked background apps recorded yet. Turn on the Data Blocker to catch leaks & launcher auth attempts.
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
                            onClick={() => handleSmartAuthAction(b)}
                            className="px-2.5 py-1 rounded bg-sky-600 hover:bg-sky-500 text-white text-[11px] font-semibold"
                          >
                            {snap.role === "client" ? "Request 30s" : "Allow 30s"}
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {/* TAB 4: LAN FIXER & OFFLINE PC HOTSPOT */}
          {tab === "fixer" && (
            <div className="space-y-5">
              {/* Auto LAN Health & Fixer */}
              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-4">
                <div className="flex items-center justify-between">
                  <div>
                    <h3 className="text-sm font-bold text-white flex items-center gap-2">
                      <Wrench className="w-4 h-4 text-emerald-400" /> Auto LAN Connection Fixer
                    </h3>
                    <p className="text-xs text-slate-400">
                      Fixes Public Wi-Fi blocking, sets Wi-Fi adapter priority metric to 1, and checks for AP Isolation. Auto-restores on exit.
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
                      <div className="text-slate-400 text-[11px]">Active Adapter</div>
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
                      <div className="text-[11px] text-slate-400">Needs Private for LAN</div>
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
                      <div className="text-[11px] text-slate-400">Target: 1 (Beats WSL/VPN)</div>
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

                {/* LAN Broadcast Relay Toggle */}
                <div className="pt-3 border-t border-surface-700 flex items-center justify-between">
                  <div>
                    <div className="text-xs font-semibold text-white">LAN Broadcast Relay (Stubborn Game Fixer)</div>
                    <div className="text-[11px] text-slate-400">
                      Rebroadcasts Minecraft &amp; older LAN game discovery packets across the active Wi-Fi subnet.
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

              {/* Offline PC Hotspot Mode */}
              <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
                <div>
                  <h3 className="text-sm font-bold text-white flex items-center gap-2">
                    <Wifi className="w-4 h-4 text-sky-400" /> Offline PC Hotspot Mode (Zero Internet Needed)
                  </h3>
                  <p className="text-xs text-slate-400">
                    Uses Windows Wi-Fi Direct Legacy AP to create a real WPA2 hotspot directly from your laptop without needing an internet connection.
                  </p>
                </div>
                <div className="grid grid-cols-3 gap-3">
                  <input
                    value={hotspotSsid}
                    onChange={(e) => setHotspotSsid(e.target.value)}
                    placeholder="Hotspot SSID"
                    className="px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                  />
                  <input
                    value={hotspotPass}
                    onChange={(e) => setHotspotPass(e.target.value)}
                    placeholder="WPA2 Password (8+ chars)"
                    className="px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                  />
                  {snap?.hotspot.active ? (
                    <button
                      onClick={async () => {
                        await api.stopHotspot();
                        refreshAll();
                        notify("Offline PC Hotspot stopped.", "info");
                      }}
                      className="px-4 py-2 rounded-lg bg-rose-600 hover:bg-rose-500 text-white text-xs font-semibold"
                    >
                      Stop Offline Hotspot
                    </button>
                  ) : (
                    <button
                      onClick={async () => {
                        try {
                          const st = await api.startHotspot(hotspotSsid, hotspotPass);
                          refreshAll();
                          notify(st.message, "ok");
                        } catch (e) {
                          notify(String(e), "warn");
                        }
                      }}
                      className="px-4 py-2 rounded-lg bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold"
                    >
                      Start Offline Hotspot
                    </button>
                  )}
                </div>
                {snap?.hotspot.active && (
                  <div className="px-3 py-2 rounded-lg bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 text-xs flex items-center gap-2">
                    <CheckCircle2 className="w-4 h-4" /> Broadcasting Wi-Fi:{" "}
                    <strong>{snap.hotspot.ssid}</strong> • Password:{" "}
                    <code className="text-white">{snap.hotspot.password}</code>
                  </div>
                )}
              </div>
            </div>
          )}

          {/* TAB 5: LAN FILE & MOD DROP */}
          {tab === "files" && (
            <div className="space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <h2 className="text-lg font-bold text-white">LAN File &amp; Mod Drop</h2>
                  <p className="text-xs text-slate-400">
                    Transfer mods, maps, and patches directly over Wi-Fi at full local speed — 0 B mobile data used.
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
                  <input
                    value={dropPeerIp}
                    onChange={(e) => setDropPeerIp(e.target.value)}
                    placeholder="Target Peer IP (e.g. 192.168.43.12)"
                    className="col-span-4 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white font-mono"
                  />
                  <input
                    value={dropFilePath}
                    onChange={(e) => setDropFilePath(e.target.value)}
                    placeholder="Full file path on this PC (e.g. C:\Mods\pack.zip)"
                    className="col-span-6 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
                  />
                  <button
                    onClick={async () => {
                      if (!dropPeerIp || !dropFilePath) return;
                      try {
                        const peerName =
                          snap?.peers.find((p) => p.ip === dropPeerIp)?.username || dropPeerIp;
                        await api.sendFile(dropPeerIp, peerName, dropFilePath);
                        notify("File transfer finished!", "ok");
                        api.getTransfers().then(setTransfers);
                      } catch (e) {
                        notify(String(e), "warn");
                      }
                    }}
                    className="col-span-2 px-3 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold flex items-center justify-center gap-1"
                  >
                    <Send className="w-3.5 h-3.5" /> Send Over LAN
                  </button>
                </div>
              </div>

              <div className="space-y-2">
                {transfers.map((t) => {
                  const pct =
                    t.total_bytes > 0
                      ? Math.min(100, Math.round((t.bytes_transferred / t.total_bytes) * 100))
                      : 0;
                  return (
                    <div
                      key={t.transfer_id}
                      className="p-3 rounded-lg bg-surface-900 border border-surface-700 space-y-1.5 text-xs"
                    >
                      <div className="flex items-center justify-between">
                        <span className="font-semibold text-white">
                          {t.direction === "send" ? "↑ Sending" : "↓ Receiving"} {t.filename}
                        </span>
                        <span className="text-slate-400 font-mono">
                          {formatBytes(t.bytes_transferred)} / {formatBytes(t.total_bytes)} ({pct}%)
                        </span>
                      </div>
                      <div className="w-full h-1.5 rounded-full bg-surface-800 overflow-hidden">
                        <div
                          className="h-full bg-emerald-500 transition-all"
                          style={{ width: `${pct}%` }}
                        />
                      </div>
                      <div className="text-[11px] text-slate-400 flex justify-between">
                        <span>
                          Peer: {t.peer_name} ({t.peer_ip})
                        </span>
                        <span className="uppercase text-emerald-400">{t.status}</span>
                      </div>
                    </div>
                  );
                })}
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
          <span>v1.0.0</span>
        </div>
      </footer>

      {/* RIGHT-CLICK CONTEXT MENU (RADMIN STYLE) */}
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
            <Send className="w-3.5 h-3.5 text-indigo-400" /> Send File / Mod
          </button>
          {snap?.role === "host" && ctxMenu.peer.connected_to_host && (
            <>
              <div className="my-1 border-t border-surface-700" />
              <button
                onClick={async () => {
                  setSnap(await api.hostSetPeerPolicy(ctxMenu.peer.peer_id, "block_all"));
                  notify(`Blocked internet for ${ctxMenu.peer.username}`, "ok");
                }}
                className="w-full px-3 py-2 text-left hover:bg-surface-700 text-emerald-300 flex items-center gap-2"
              >
                <Lock className="w-3.5 h-3.5" /> Block Internet (LAN-Only)
              </button>
              <button
                onClick={async () => {
                  setSnap(await api.hostSetPeerPolicy(ctxMenu.peer.peer_id, "timed_peek", 60));
                  notify(`Granted 60s Internet Peek to ${ctxMenu.peer.username}`, "info");
                }}
                className="w-full px-3 py-2 text-left hover:bg-surface-700 text-amber-300 flex items-center gap-2"
              >
                <Zap className="w-3.5 h-3.5" /> Grant 60s Internet Peek
              </button>
              <button
                onClick={async () => {
                  setSnap(await api.hostKickPeer(ctxMenu.peer.peer_id));
                  notify(`Kicked ${ctxMenu.peer.username}`, "info");
                }}
                className="w-full px-3 py-2 text-left hover:bg-rose-900/50 text-rose-300 flex items-center gap-2"
              >
                <X className="w-3.5 h-3.5" /> Kick from Room
              </button>
            </>
          )}
        </div>
      )}

      {/* HOST ROOM MODAL */}
      {showHostModal && (
        <div className="fixed inset-0 z-50 bg-black/70 flex items-center justify-center">
          <div className="w-96 rounded-xl bg-surface-900 border border-surface-700 p-5 space-y-4">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-white flex items-center gap-2">
                <Crown className="w-4 h-4 text-amber-400" /> Host LanGuard Room
              </h3>
              <button onClick={() => setShowHostModal(false)} className="text-slate-400 hover:text-white">
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="space-y-2.5 text-xs">
              <div>
                <label className="text-slate-400 block mb-1">Room Name</label>
                <input
                  value={roomNameInput}
                  onChange={(e) => setRoomNameInput(e.target.value)}
                  className="w-full px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-white"
                />
              </div>
              <div>
                <label className="text-slate-400 block mb-1">4-Digit Room PIN (Protects Client Firewalls)</label>
                <input
                  value={pinInput}
                  onChange={(e) => setPinInput(e.target.value)}
                  className="w-full px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-white font-mono"
                />
              </div>
              <label className="flex items-center gap-2 text-slate-300 pt-1">
                <input
                  type="checkbox"
                  checked={blockHostOnStart}
                  onChange={(e) => setBlockHostOnStart(e.target.checked)}
                />
                Also enable LAN-Only Data Blocker on this Host PC
              </label>
            </div>
            <button
              onClick={handleStartHost}
              className="w-full py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold"
            >
              Start Hosting
            </button>
          </div>
        </div>
      )}

      {/* JOIN ROOM MODAL */}
      {showJoinModal && (
        <div className="fixed inset-0 z-50 bg-black/70 flex items-center justify-center">
          <div className="w-96 rounded-xl bg-surface-900 border border-surface-700 p-5 space-y-4">
            <div className="flex items-center justify-between">
              <h3 className="font-bold text-white flex items-center gap-2">
                <Users className="w-4 h-4 text-sky-400" /> Join Host Room
              </h3>
              <button onClick={() => setShowJoinModal(false)} className="text-slate-400 hover:text-white">
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="space-y-2.5 text-xs">
              <div>
                <label className="text-slate-400 block mb-1">Host LAN IPv4 Address</label>
                <input
                  value={joinHostIp}
                  onChange={(e) => setJoinHostIp(e.target.value)}
                  placeholder="e.g. 192.168.43.15"
                  className="w-full px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-white font-mono"
                />
              </div>
              <div>
                <label className="text-slate-400 block mb-1">Room PIN</label>
                <input
                  value={joinPin}
                  onChange={(e) => setJoinPin(e.target.value)}
                  placeholder="4-digit PIN from Host"
                  className="w-full px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-white font-mono"
                />
              </div>
            </div>
            <button
              onClick={handleJoinRoom}
              className="w-full py-2 rounded-lg bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold"
            >
              Join &amp; Enable LAN-Only Shield
            </button>
          </div>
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
