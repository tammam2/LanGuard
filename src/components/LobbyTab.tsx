import { Copy, Gamepad2, Lock, Radio, RefreshCw, Send, Terminal, Unlock } from "lucide-react";
import { api } from "../api";
import type { AppSnapshot, PeerInfo } from "../types";
import { getPeerBadgeClasses, getPeerDeviceBadge } from "../utils/format";

interface LobbyTabProps {
  snap: AppSnapshot | null;
  refreshing: boolean;
  onManualRefresh: () => void;
  onCopyText: (text: string, label: string) => void;
  onOpenContextMenu: (x: number, y: number, peer: PeerInfo) => void;
  onSendToPeer: (peerIp: string) => void;
}

export function LobbyTab({
  snap,
  refreshing,
  onManualRefresh,
  onCopyText,
  onOpenContextMenu,
  onSendToPeer,
}: LobbyTabProps) {
  return (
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
            onClick={onManualRefresh}
            disabled={refreshing}
            className="px-3 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold flex items-center gap-1.5 transition"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${refreshing ? "animate-spin" : ""}`} />
            Refresh
          </button>
          <button
            onClick={() => onCopyText(snap?.local_ip ?? "", "My LAN IP")}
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
              const badge = getPeerDeviceBadge(peer);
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
                    onOpenContextMenu(e.clientX, e.clientY, peer);
                  }}
                  className="hover:bg-surface-800/60 cursor-context-menu transition"
                >
                  <td className="px-4 py-3">
                    <div className="font-semibold text-white flex items-center gap-1.5">
                      <span className="w-2 h-2 rounded-full bg-emerald-400" />
                      <span>{peer.username}</span>
                      <span
                        className={`px-1.5 py-0.5 rounded text-[10px] font-bold leading-none ${getPeerBadgeClasses(badge)}`}
                      >
                        {badge}
                      </span>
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
                            onClick={() => onCopyText(`${g.ip}:${g.port}`, `${g.game_name} Server`)}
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
                        onClick={() => onCopyText(peer.ip, "Peer IP")}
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
                        onClick={() => onSendToPeer(peer.ip)}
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
  );
}
