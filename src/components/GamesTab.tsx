import { FolderOpen, Plus, ShieldCheck, Trash2 } from "lucide-react";
import { api } from "../api";
import type { AppSnapshot, BlockedAppEvent, GameProfile } from "../types";
import type { ToastKind } from "../utils/uiTypes";

interface GamesTabProps {
  snap: AppSnapshot | null;
  profiles: GameProfile[];
  unblockExeInput: string;
  newProfName: string;
  newProfExe: string;
  newProfPorts: string;
  setUnblockExeInput: (value: string) => void;
  setNewProfName: (value: string) => void;
  setNewProfExe: (value: string) => void;
  setNewProfPorts: (value: string) => void;
  setProfiles: (profiles: GameProfile[]) => void;
  setSnap: (snap: AppSnapshot) => void;
  onUnblockExe: (exePath: string) => void;
  onSmartAuthPeek: (ev: BlockedAppEvent) => void;
  notify: (text: string, kind?: ToastKind) => void;
}

export function GamesTab({
  snap,
  profiles,
  unblockExeInput,
  newProfName,
  newProfExe,
  newProfPorts,
  setUnblockExeInput,
  setNewProfName,
  setNewProfExe,
  setNewProfPorts,
  setProfiles,
  setSnap,
  onUnblockExe,
  onSmartAuthPeek,
  notify,
}: GamesTabProps) {
  return (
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
            onClick={() => onUnblockExe(unblockExeInput)}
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
                  onClick={() => onUnblockExe(prof.exe_path)}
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
                true,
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
                    onClick={() => onSmartAuthPeek(b)}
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
  );
}
