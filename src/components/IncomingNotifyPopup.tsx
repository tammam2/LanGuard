import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { File, Files, Folder } from "lucide-react";
import { api } from "../api";
import type { PendingIncomingTransfer } from "../types";
import { formatBytes } from "../utils/format";

export function IncomingNotifyPopup() {
  const [pending, setPending] = useState<PendingIncomingTransfer | null>(null);
  const [busy, setBusy] = useState(false);

  const loadPending = async () => {
    try {
      const s = await api.getAppSnapshot();
      setPending(s.pending_incoming[0] ?? null);
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    loadPending();
    const u1 = listen<PendingIncomingTransfer>("languard://incoming", (ev) => {
      setPending(ev.payload);
    });
    const u2 = listen("languard://pending-cleared", () => {
      setPending(null);
      api.closeNotifyPopup().catch(() => {});
    });
    return () => {
      u1.then((f) => f());
      u2.then((f) => f());
    };
  }, []);

  const respond = async (accept: boolean, trust = false) => {
    if (!pending || busy) return;
    setBusy(true);
    try {
      await api.respondIncomingTransfer(pending.transfer_id, accept, trust);
      await loadPending();
    } finally {
      setBusy(false);
    }
  };

  if (!pending) {
    return (
      <div className="h-screen w-screen bg-[#0b1120] text-slate-300 flex items-center justify-center text-xs">
        Waiting for incoming transfer...
      </div>
    );
  }

  const isBatch = (pending.batch_total ?? 1) > 1;

  return (
    <div className="h-screen w-screen bg-[#0b1120] text-slate-100 border border-emerald-500/50 rounded-xl p-3.5 flex flex-col justify-between select-none overflow-hidden shadow-2xl">
      <div className="flex items-start gap-2.5">
        <div className="w-9 h-9 rounded-lg bg-emerald-500/15 border border-emerald-500/40 flex items-center justify-center shrink-0">
          {pending.is_folder ? (
            <Folder className="w-5 h-5 text-amber-400" />
          ) : isBatch ? (
            <Files className="w-5 h-5 text-emerald-400" />
          ) : (
            <File className="w-5 h-5 text-emerald-400" />
          )}
        </div>
        <div className="min-w-0 flex-1">
          <div className="text-[11px] uppercase tracking-wider font-bold text-emerald-400">
            {isBatch ? `Incoming Batch (${pending.batch_total} files)` : "Incoming LAN Drop"}
          </div>
          <div className="text-xs text-slate-300 truncate">
            From <span className="font-semibold text-white">{pending.sender_name}</span> ({pending.sender_ip})
          </div>
          <div className="mt-1 text-sm font-semibold text-white truncate" title={pending.filename}>
            {pending.filename}
          </div>
          <div className="text-[11px] font-mono text-slate-400">
            {formatBytes(pending.total_bytes)}
            {pending.is_folder ? ` • Folder (${pending.file_count} files)` : ""}
          </div>
        </div>
      </div>

      <div className="flex items-center gap-2 pt-2">
        <button
          disabled={busy}
          onClick={() => respond(true, false)}
          className="flex-1 py-1.5 px-3 rounded-lg bg-emerald-500 hover:bg-emerald-400 text-slate-950 font-bold text-xs transition disabled:opacity-50"
        >
          Allow
        </button>
        <button
          disabled={busy}
          onClick={() => respond(true, true)}
          className="py-1.5 px-2.5 rounded-lg bg-sky-500/20 hover:bg-sky-500/30 border border-sky-400/40 text-sky-300 font-semibold text-xs transition disabled:opacity-50"
          title="Auto-accept from this sender for 5 minutes"
        >
          Allow 5m
        </button>
        <button
          disabled={busy}
          onClick={() => respond(false, false)}
          className="py-1.5 px-3 rounded-lg bg-rose-500/20 hover:bg-rose-500/30 border border-rose-500/40 text-rose-300 font-semibold text-xs transition disabled:opacity-50"
        >
          Reject
        </button>
      </div>
    </div>
  );
}
