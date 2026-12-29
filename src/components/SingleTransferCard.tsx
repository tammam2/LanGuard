import { Copy, ExternalLink, Pause, Play, RotateCcw, XCircle } from "lucide-react";
import { api } from "../api";
import type { FileTransferProgress } from "../types";
import { formatBytes, formatBytesPerSec, formatEta, isHttpUrl } from "../utils/format";
import {
  calcItemPercent,
  isActiveTransferStatus,
  isErrorTransferStatus,
  isReceiveDirection,
  isSendDirection,
  isTransferringStatus,
  isWaitingStatus,
} from "../utils/transfers";
import type { ToastKind } from "../utils/uiTypes";

interface SingleTransferCardProps {
  transfer: FileTransferProgress;
  onCancelTransfer: (transferId: string) => void;
  onCopyText: (text: string, label: string) => void;
  refreshAll: () => Promise<void>;
  notify: (text: string, kind?: ToastKind) => void;
}

export function SingleTransferCard({
  transfer: t,
  onCancelTransfer,
  onCopyText,
  refreshAll,
  notify,
}: SingleTransferCardProps) {
  const pct = calcItemPercent(t);
  const isRecv = isReceiveDirection(t.direction);
  const isPaused = Boolean(t.paused || t.status === "paused");
  const isPeerPaused = Boolean(t.peer_paused && !isPaused);
  const isWaiting = isWaitingStatus(t.status);
  const isTransferringNow = isTransferringStatus(t.status);
  const isActive = isActiveTransferStatus(t.status);
  const canRetry = Boolean(t.can_retry && isSendDirection(t.direction));
  const statusColor = isErrorTransferStatus(t.status)
    ? "text-rose-400"
    : t.status === "cancelled" || isPaused || isPeerPaused
    ? "text-amber-400"
    : isWaiting
    ? "text-amber-300"
    : "text-emerald-400";
  const barColor =
    t.status === "rejected" || t.status === "failed" || t.status.startsWith("failed")
      ? "bg-rose-500"
      : t.status === "cancelled" || isPaused || isPeerPaused
      ? "bg-amber-500"
      : "bg-emerald-500";
  const etaLabel = formatEta(t.eta_secs);

  return (
    <div className="p-3 rounded-lg bg-surface-900 border border-surface-700 space-y-2 text-xs">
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
          {isTransferringNow && !isPeerPaused && t.speed_bps > 0 && (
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
          {t.sha256_verified === true && (
            <span className="px-1.5 py-0.5 rounded bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 text-[10px] font-semibold">
              SHA-256 ✓
            </span>
          )}
          {isActive && (
            <>
              {isPeerPaused ? (
                <span className="px-2 py-0.5 rounded bg-amber-500/15 border border-amber-500/35 text-amber-300 text-[11px] font-semibold">
                  Paused by peer
                </span>
              ) : !isWaiting ? (
                <button
                  onClick={async () => {
                    const paused = await api.togglePauseTransfer(t.transfer_id).catch(() => false);
                    notify(paused ? "Transfer paused." : "Transfer resumed.", "info");
                    refreshAll();
                  }}
                  title={isPaused ? "Resume transfer" : "Pause transfer"}
                  className="px-2 py-0.5 rounded bg-amber-500/20 hover:bg-amber-500/35 border border-amber-500/40 text-amber-300 text-[11px] font-semibold flex items-center gap-1"
                >
                  {isPaused ? <Play className="w-3 h-3" /> : <Pause className="w-3 h-3" />}
                  {isPaused ? "Resume" : "Pause"}
                </button>
              ) : null}
              <button
                onClick={() => onCancelTransfer(t.transfer_id)}
                title="Cancel transfer"
                className="px-2 py-0.5 rounded bg-rose-500/20 hover:bg-rose-500/35 border border-rose-500/40 text-rose-300 text-[11px] font-semibold flex items-center gap-1"
              >
                <XCircle className="w-3 h-3" /> Cancel
              </button>
            </>
          )}
          {canRetry && (
            <button
              onClick={async () => {
                try {
                  await api.retryTransfer(t.transfer_id);
                  notify("Resuming transfer from last saved byte...", "ok");
                } catch (e) {
                  notify(String(e), "warn");
                }
              }}
              title="Resume from last saved byte"
              className="px-2 py-0.5 rounded bg-sky-500/20 hover:bg-sky-500/35 border border-sky-500/40 text-sky-300 text-[11px] font-semibold flex items-center gap-1"
            >
              <RotateCcw className="w-3 h-3" /> Retry
            </button>
          )}
          {isRecv && !t.is_text && t.status === "completed" && t.saved_path && (
            <button
              onClick={() => api.openFilePath(t.saved_path!)}
              className="px-2 py-0.5 rounded bg-sky-600/25 hover:bg-sky-600/40 border border-sky-500/30 text-sky-300 text-[11px] font-semibold flex items-center gap-1"
            >
              <ExternalLink className="w-3 h-3" /> Open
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
              onClick={() => onCopyText(t.text_content!, "text")}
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
          <div className={`h-full transition-all ${barColor}`} style={{ width: `${pct}%` }} />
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
          {isPeerPaused ? "PAUSED BY PEER" : t.status.replace(/_/g, " ")}
        </span>
      </div>
    </div>
  );
}
