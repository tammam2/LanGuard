import { ChevronDown, ChevronRight, ExternalLink, File } from "lucide-react";
import { api } from "../api";
import { formatBytes, formatBytesPerSec, formatEta } from "../utils/format";
import {
  calcItemPercent,
  isActiveTransferStatus,
  isReceiveDirection,
  type DisplayBatchEntry,
} from "../utils/transfers";

interface BatchTransferCardProps {
  entry: DisplayBatchEntry;
  isExpanded: boolean;
  onToggleExpand: () => void;
  onCancelTransfer: (transferId: string) => void;
}

export function BatchTransferCard({
  entry,
  isExpanded,
  onToggleExpand,
  onCancelTransfer,
}: BatchTransferCardProps) {
  const isRecv = isReceiveDirection(entry.direction);
  const totalBytes = entry.items.reduce((acc, x) => acc + x.total_bytes, 0);
  const doneBytes = entry.items.reduce((acc, x) => acc + x.bytes_transferred, 0);
  const completedCount = entry.items.filter((x) => x.status === "completed").length;
  const activeItem = entry.items.find((x) => isActiveTransferStatus(x.status));
  const pct = totalBytes > 0 ? Math.min(100, Math.round((doneBytes / totalBytes) * 100)) : 100;
  const countLabel = Math.max(entry.items.length, entry.totalExpected);
  const firstFile = entry.items[entry.items.length - 1]?.filename ?? "Files";

  return (
    <div className="rounded-lg bg-surface-900 border border-surface-700 overflow-hidden text-xs">
      <div
        onClick={onToggleExpand}
        className="p-3 cursor-pointer hover:bg-surface-800/50 transition space-y-2"
      >
        <div className="flex items-center justify-between gap-2">
          <span className="font-semibold text-white flex items-center gap-2 min-w-0">
            {isExpanded ? (
              <ChevronDown className="w-4 h-4 text-emerald-400 shrink-0" />
            ) : (
              <ChevronRight className="w-4 h-4 text-slate-400 shrink-0" />
            )}
            <span
              className={`px-1.5 py-0.5 rounded text-[10px] font-bold shrink-0 ${
                isRecv
                  ? "bg-sky-500/20 text-sky-300 border border-sky-500/30"
                  : "bg-indigo-500/20 text-indigo-300 border border-indigo-500/30"
              }`}
            >
              {isRecv ? "RECEIVED" : "SENT"}
            </span>
            <span className="px-1.5 py-0.5 rounded bg-emerald-500/15 border border-emerald-500/35 text-emerald-300 text-[10px] font-bold shrink-0">
              {countLabel} FILES
            </span>
            <span className="truncate text-slate-200">
              {firstFile} + {countLabel - 1} more
            </span>
          </span>
          <div className="flex items-center gap-2 shrink-0">
            {activeItem && activeItem.speed_bps > 0 && (
              <span className="px-2 py-0.5 rounded bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 font-mono text-[11px]">
                {formatBytesPerSec(activeItem.speed_bps)}
                {formatEta(activeItem.eta_secs) ? ` • ${formatEta(activeItem.eta_secs)}` : ""}
              </span>
            )}
            <span className="text-slate-400 font-mono">
              {formatBytes(doneBytes)} / {formatBytes(totalBytes)} ({pct}%)
            </span>
          </div>
        </div>

        <div className="w-full h-1.5 rounded-full bg-surface-800 overflow-hidden">
          <div className="h-full bg-emerald-500 transition-all" style={{ width: `${pct}%` }} />
        </div>

        <div className="text-[11px] text-slate-400 flex justify-between items-center">
          <span>
            <span className="text-slate-300 font-medium">
              {isRecv ? "From:" : "To:"} {entry.peerName}
            </span>{" "}
            <span className="font-mono text-slate-500">({entry.peerIp})</span> •{" "}
            <span className="text-emerald-400/90">
              Click to {isExpanded ? "collapse" : `view all ${entry.items.length} files`}
            </span>
          </span>
          <span className="uppercase font-semibold text-emerald-400">
            {completedCount}/{countLabel} DONE
          </span>
        </div>
      </div>

      {isExpanded && (
        <div className="border-t border-surface-800 bg-surface-950/70 divide-y divide-surface-800/80">
          {entry.items.map((child) => {
            const cpct = calcItemPercent(child);
            const childActive = isActiveTransferStatus(child.status);
            return (
              <div
                key={child.transfer_id}
                className="px-4 py-2 flex items-center justify-between gap-2 text-[11px]"
              >
                <span className="flex items-center gap-2 min-w-0 text-slate-200">
                  <File className="w-3.5 h-3.5 text-sky-400 shrink-0" />
                  <span className="truncate">{child.filename}</span>
                </span>
                <div className="flex items-center gap-2 shrink-0">
                  <span className="font-mono text-slate-400">
                    {formatBytes(child.total_bytes)} ({cpct}%)
                  </span>
                  {childActive && (
                    <button
                      onClick={() => onCancelTransfer(child.transfer_id)}
                      className="px-2 py-0.5 rounded bg-rose-500/20 text-rose-300 border border-rose-500/30"
                    >
                      Cancel
                    </button>
                  )}
                  {isRecv && child.status === "completed" && child.saved_path && (
                    <button
                      onClick={() => api.openFilePath(child.saved_path!)}
                      className="px-2 py-0.5 rounded bg-sky-600/25 hover:bg-sky-600/40 text-sky-300 border border-sky-500/30 flex items-center gap-1"
                    >
                      <ExternalLink className="w-3 h-3" /> Open
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
