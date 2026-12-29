import type React from "react";
import { Shield, ShieldAlert, ShieldCheck, Wifi, Zap } from "lucide-react";
import { api } from "../api";
import type { AppSnapshot } from "../types";
import type { ToastKind } from "../utils/uiTypes";

interface TopBarProps {
  snap: AppSnapshot | null;
  onAdapterChange: (e: React.ChangeEvent<HTMLSelectElement>) => void;
  onToggleDataBlock: () => void;
  setSnap: (snap: AppSnapshot) => void;
  notify: (text: string, kind?: ToastKind) => void;
}

export function TopBar({
  snap,
  onAdapterChange,
  onToggleDataBlock,
  setSnap,
  notify,
}: TopBarProps) {
  return (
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
                onChange={onAdapterChange}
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
          onClick={onToggleDataBlock}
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
  );
}
