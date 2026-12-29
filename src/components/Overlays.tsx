import { Copy, Folder, HardDriveUpload, Send, Terminal, UploadCloud } from "lucide-react";
import { api } from "../api";
import type { PendingIncomingTransfer } from "../types";
import { formatBytes } from "../utils/format";
import type { PeerContextMenuState, ToastMessage } from "../utils/uiTypes";

export function DragDropOverlay() {
  return (
    <div className="fixed inset-0 z-50 bg-emerald-950/85 backdrop-blur-sm border-4 border-dashed border-emerald-400 flex flex-col items-center justify-center gap-3 pointer-events-none">
      <div className="w-16 h-16 rounded-2xl bg-emerald-500/20 border border-emerald-400/60 flex items-center justify-center">
        <UploadCloud className="w-9 h-9 text-emerald-300" />
      </div>
      <div className="text-xl font-bold text-white">Drop Files or Folder to Send Over LAN</div>
      <div className="text-xs text-emerald-200">
        Single files, multiple images, or an entire game folder — ready to send immediately
      </div>
    </div>
  );
}

interface IncomingTransferModalProps {
  incoming: PendingIncomingTransfer;
  onRespond: (req: PendingIncomingTransfer, accept: boolean, trustSender?: boolean) => void;
}

export function IncomingTransferModal({ incoming, onRespond }: IncomingTransferModalProps) {
  return (
    <div className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="w-full max-w-md rounded-2xl bg-surface-900 border border-emerald-500/40 shadow-2xl p-5 space-y-4">
        <div className="flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-emerald-500/15 border border-emerald-500/40 flex items-center justify-center shrink-0">
            {incoming.is_folder ? (
              <Folder className="w-5 h-5 text-amber-400" />
            ) : (
              <HardDriveUpload className="w-5 h-5 text-emerald-400" />
            )}
          </div>
          <div>
            <h3 className="text-sm font-bold text-white">Incoming LAN Transfer</h3>
            <p className="text-xs text-slate-400">
              <strong className="text-emerald-300">{incoming.sender_name}</strong>{" "}
              <span className="font-mono text-slate-500">({incoming.sender_ip})</span> wants to send you:
            </p>
          </div>
        </div>

        <div className="p-3 rounded-xl bg-surface-950 border border-surface-700 space-y-1">
          <div className="text-sm font-semibold text-white break-all">
            {incoming.batch_total && incoming.batch_total > 1
              ? `${incoming.filename} (+ ${incoming.batch_total - 1} more files)`
              : incoming.filename}
          </div>
          <div className="text-xs text-slate-400 font-mono">
            {formatBytes(incoming.total_bytes)}
            {incoming.is_folder
              ? ` • Folder (${incoming.file_count} files)`
              : incoming.batch_total && incoming.batch_total > 1
              ? ` • Batch of ${incoming.batch_total} files`
              : " • File"}
          </div>
        </div>

        <div className="flex items-center justify-end gap-2">
          <button
            onClick={() => onRespond(incoming, false, false)}
            className="px-3.5 py-2 rounded-lg bg-rose-600/20 hover:bg-rose-600/35 border border-rose-500/40 text-rose-300 text-xs font-semibold"
          >
            Reject
          </button>
          <button
            onClick={() => onRespond(incoming, true, true)}
            className="px-3.5 py-2 rounded-lg bg-sky-600/20 hover:bg-sky-600/35 border border-sky-500/40 text-sky-300 text-xs font-semibold"
          >
            Allow &amp; Trust 5 min
          </button>
          <button
            onClick={() => onRespond(incoming, true, false)}
            className="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold"
          >
            Allow
          </button>
        </div>
      </div>
    </div>
  );
}

interface PeerContextMenuProps {
  ctxMenu: PeerContextMenuState;
  onCopyIp: (ip: string, label: string) => void;
  onSendFile: (ip: string) => void;
}

export function PeerContextMenu({ ctxMenu, onCopyIp, onSendFile }: PeerContextMenuProps) {
  return (
    <div
      style={{ top: ctxMenu.y, left: ctxMenu.x }}
      className="fixed z-50 w-52 rounded-lg bg-surface-800 border border-surface-600 shadow-2xl py-1 text-xs"
    >
      <div className="px-3 py-1.5 text-[10px] uppercase tracking-wider text-slate-400 border-b border-surface-700">
        {ctxMenu.peer.username} ({ctxMenu.peer.ip})
      </div>
      <button
        onClick={() => onCopyIp(ctxMenu.peer.ip, "IPv4")}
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
        onClick={() => onSendFile(ctxMenu.peer.ip)}
        className="w-full px-3 py-2 text-left hover:bg-surface-700 flex items-center gap-2"
      >
        <Send className="w-3.5 h-3.5 text-indigo-400" /> Send File / Game Folder
      </button>
    </div>
  );
}

export function ToastBanner({ toast }: { toast: ToastMessage }) {
  return (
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
  );
}
