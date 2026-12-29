import type React from "react";
import { Clipboard, File, Files, Folder, FolderOpen, Link2, Send, Trash2, X } from "lucide-react";
import { api } from "../api";
import type { AppSnapshot, FileTransferProgress } from "../types";
import { getPeerBadgeClasses, getPeerDeviceBadge, pathLeaf } from "../utils/format";
import { partitionTransfers } from "../utils/transfers";
import type { ToastKind, TransferFilter } from "../utils/uiTypes";
import { BatchTransferCard } from "./BatchTransferCard";
import { SingleTransferCard } from "./SingleTransferCard";

interface FilesTabProps {
  snap: AppSnapshot | null;
  transfers: FileTransferProgress[];
  transferFilter: TransferFilter;
  expandedBatches: Record<string, boolean>;
  dropPeerIp: string;
  dropPaths: string[];
  dropText: string;
  sendingDrop: boolean;
  sendingText: boolean;
  setTransferFilter: (filter: TransferFilter) => void;
  setExpandedBatches: React.Dispatch<React.SetStateAction<Record<string, boolean>>>;
  setDropPeerIp: (ip: string) => void;
  setDropPaths: React.Dispatch<React.SetStateAction<string[]>>;
  setDropText: (text: string) => void;
  onPickDropFiles: () => void;
  onPickDropFolder: () => void;
  onSendDrop: () => void;
  onSendTextDrop: () => void;
  onPasteClipboard: () => void;
  onCancelTransfer: (transferId: string) => void;
  onClearHistory: () => void;
  onCopyText: (text: string, label: string) => void;
  refreshAll: () => Promise<void>;
  notify: (text: string, kind?: ToastKind) => void;
}

export function FilesTab({
  snap,
  transfers,
  transferFilter,
  expandedBatches,
  dropPeerIp,
  dropPaths,
  dropText,
  sendingDrop,
  sendingText,
  setTransferFilter,
  setExpandedBatches,
  setDropPeerIp,
  setDropPaths,
  setDropText,
  onPickDropFiles,
  onPickDropFolder,
  onSendDrop,
  onSendTextDrop,
  onPasteClipboard,
  onCancelTransfer,
  onClearHistory,
  onCopyText,
  refreshAll,
  notify,
}: FilesTabProps) {
  const { fileTransfers, textTransfers, receivedFiles, sentFiles, displayEntries } =
    partitionTransfers(transfers, transferFilter);
  const selectedPeer = snap?.peers.find((p) => p.ip === dropPeerIp) ?? null;
  const selectedBadge = selectedPeer ? getPeerDeviceBadge(selectedPeer) : null;

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between gap-2">
        <div>
          <h2 className="text-lg font-bold text-white">LAN File, Folder &amp; Clipboard Drop</h2>
          <p className="text-xs text-slate-400">
            Drag &amp; drop files or folders anywhere into this window, or pick them below — 0 B internet used.
          </p>
        </div>
        <button
          onClick={() => api.openDropsFolder()}
          className="px-3 py-1.5 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs flex items-center gap-1.5 shrink-0"
        >
          <FolderOpen className="w-3.5 h-3.5 text-amber-400" /> Open Drops Folder
        </button>
      </div>

      <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
        <div className="grid grid-cols-12 gap-2">
          <select
            value={selectedPeer ? dropPeerIp : ""}
            onChange={(e) => {
              if (e.target.value) setDropPeerIp(e.target.value);
            }}
            className="col-span-5 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-slate-200"
          >
            <option value="">Select discovered LAN peer...</option>
            {snap?.peers.map((p) => (
              <option key={p.peer_id} value={p.ip}>
                [{getPeerDeviceBadge(p)}] {p.username} ({p.ip})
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
        {selectedPeer && selectedBadge && (
          <div className="flex items-center gap-1.5 text-[11px] text-slate-400">
            <span>Target:</span>
            <span className="text-slate-200 font-semibold">{selectedPeer.username}</span>
            <span
              className={`px-1.5 py-0.5 rounded text-[10px] font-bold leading-none ${getPeerBadgeClasses(selectedBadge)}`}
            >
              {selectedBadge}
            </span>
          </div>
        )}

        {/* File / Multi-File / Folder Row + Drag-and-Drop Queue */}
        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={onPickDropFiles}
            className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 font-semibold flex items-center gap-1.5"
          >
            <Files className="w-3.5 h-3.5 text-sky-400" /> Pick File(s)
          </button>
          <button
            onClick={onPickDropFolder}
            className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 font-semibold flex items-center gap-1.5"
          >
            <Folder className="w-3.5 h-3.5 text-amber-400" /> Pick Folder
          </button>
          <input
            value={
              dropPaths.length === 0
                ? ""
                : dropPaths.length === 1
                ? dropPaths[0]
                : `${dropPaths.length} items ready: ${dropPaths.map(pathLeaf).slice(0, 3).join(", ")}${dropPaths.length > 3 ? "..." : ""}`
            }
            onChange={(e) => {
              const v = e.target.value;
              setDropPaths(v ? [v] : []);
            }}
            placeholder="Drag & drop files/folders here, or paste a path..."
            className="flex-1 min-w-[220px] px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
          />
          {dropPaths.length > 0 && (
            <button
              onClick={() => setDropPaths([])}
              title="Clear selection"
              className="p-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-slate-400 hover:text-white"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
          <button
            disabled={sendingDrop || !dropPeerIp || dropPaths.length === 0}
            onClick={onSendDrop}
            className="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center justify-center gap-1.5"
          >
            <Send className="w-3.5 h-3.5" />
            {sendingDrop
              ? "Sending..."
              : dropPaths.length > 1
              ? `Send ${dropPaths.length} Items`
              : "Send Over LAN"}
          </button>
        </div>

        {/* Queued Multi-File Chips */}
        {dropPaths.length > 1 && (
          <div className="flex flex-wrap gap-1.5 pt-1">
            {dropPaths.map((p, idx) => (
              <span
                key={`${p}-${idx}`}
                className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded bg-surface-800 border border-surface-600 text-[11px] text-slate-200"
              >
                <File className="w-3 h-3 text-sky-400" />
                <span className="max-w-[180px] truncate">{pathLeaf(p)}</span>
                <button
                  onClick={() => setDropPaths((prev) => prev.filter((_, i) => i !== idx))}
                  className="text-slate-400 hover:text-rose-400"
                >
                  <X className="w-3 h-3" />
                </button>
              </span>
            ))}
          </div>
        )}

        {/* Text / Link Clipboard Drop Row */}
        <div className="pt-2 border-t border-surface-800 flex items-center gap-2">
          <button
            onClick={onPasteClipboard}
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
                onSendTextDrop();
              }
            }}
            placeholder="Send a link, Wi-Fi password, or text note directly to PC / Phone..."
            className="flex-1 px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
          />
          <button
            disabled={sendingText || !dropPeerIp || !dropText.trim()}
            onClick={onSendTextDrop}
            className="px-4 py-2 rounded-lg bg-violet-600 hover:bg-violet-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-1.5 shrink-0"
          >
            <Link2 className="w-3.5 h-3.5" />
            {sendingText ? "Sending..." : "Send Text / Link"}
          </button>
        </div>
      </div>

      {/* ALL FILES / RECEIVED / SENT / TEXTS TABS + CLEAR HISTORY */}
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          {(
            [
              { id: "all", label: `All Files (${fileTransfers.length})` },
              { id: "receive", label: `Received (${receivedFiles.length})` },
              { id: "send", label: `Sent (${sentFiles.length})` },
              { id: "text", label: `Texts (${textTransfers.length})` },
            ] as const
          ).map((t) => (
            <button
              key={t.id}
              onClick={() => setTransferFilter(t.id)}
              className={`px-3 py-1.5 rounded-lg text-xs font-semibold border transition ${
                transferFilter === t.id
                  ? t.id === "text"
                    ? "bg-violet-500/20 border-violet-500/50 text-violet-300"
                    : "bg-emerald-500/20 border-emerald-500/50 text-emerald-300"
                  : "bg-surface-900 border-surface-700 text-slate-400 hover:text-white"
              }`}
            >
              {t.label}
            </button>
          ))}
        </div>
        {transfers.length > 0 && (
          <button
            onClick={onClearHistory}
            className="px-3 py-1.5 rounded-lg bg-surface-900 hover:bg-surface-800 border border-surface-700 text-xs text-slate-400 hover:text-rose-300 flex items-center gap-1.5 transition"
          >
            <Trash2 className="w-3.5 h-3.5" /> Clear History
          </button>
        )}
      </div>

      <div className="space-y-2">
        {displayEntries.length === 0 ? (
          <div className="p-6 rounded-xl bg-surface-900 border border-surface-700 text-center text-xs text-slate-400">
            {transferFilter === "text"
              ? "No text or link drops yet."
              : `No ${transferFilter === "all" ? "" : transferFilter === "receive" ? "received " : "sent "}file transfers yet.`}
          </div>
        ) : (
          displayEntries.map((entry) =>
            entry.kind === "batch" ? (
              <BatchTransferCard
                key={entry.batchKey}
                entry={entry}
                isExpanded={!!expandedBatches[entry.batchKey]}
                onToggleExpand={() =>
                  setExpandedBatches((prev) => ({
                    ...prev,
                    [entry.batchKey]: !prev[entry.batchKey],
                  }))
                }
                onCancelTransfer={onCancelTransfer}
              />
            ) : (
              <SingleTransferCard
                key={entry.item.transfer_id}
                transfer={entry.item}
                onCancelTransfer={onCancelTransfer}
                onCopyText={onCopyText}
                refreshAll={refreshAll}
                notify={notify}
              />
            )
          )
        )}
      </div>
    </div>
  );
}
