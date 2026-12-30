import React, { useState } from "react";
import {
  CheckCircle2, ChevronRight, Copy, Download, FolderOpen, QrCode, RefreshCw, RotateCcw, Save, Settings, Share2, Tv,
} from "lucide-react";
import { api } from "../api";
import type { AppSettings, AppSnapshot, PeerInfo } from "../types";
import type { ToastKind } from "../utils/uiTypes";
import { TvBoxSettingsView } from "./TvBoxSettingsView";
import { SettingsTransferSection } from "./SettingsTransferSection";

interface SettingsTabProps {
  snap: AppSnapshot | null;
  peers: PeerInfo[];
  settingsDraft: AppSettings;
  savingSettings: boolean;
  selfShareQr: string | null;
  downloadingTvApk: boolean;
  sendingTvApk: boolean;
  setSettingsDraft: React.Dispatch<React.SetStateAction<AppSettings>>;
  onSaveSettings: () => void;
  onPickReceiveFolder: () => void;
  onResetReceiveFolder: () => void;
  onToggleSelfShare: () => void;
  onStartSelfShare: () => void;
  onDownloadTvApk: () => void;
  onSendTvApk: (peerIp: string, peerName: string) => void;
  onCopyText: (text: string, label: string) => void;
  refreshAll: () => Promise<void>;
  notify: (text: string, kind?: ToastKind) => void;
}

export function SettingsTab({
  snap, peers, settingsDraft, savingSettings, selfShareQr, downloadingTvApk, sendingTvApk,
  setSettingsDraft, onSaveSettings, onPickReceiveFolder, onResetReceiveFolder,
  onToggleSelfShare, onStartSelfShare, onDownloadTvApk, onSendTvApk, onCopyText, refreshAll, notify,
}: SettingsTabProps) {
  const [showTvBoxView, setShowTvBoxView] = useState(false);

  if (showTvBoxView) {
    return (
      <TvBoxSettingsView
        snap={snap}
        peers={peers}
        downloadingTvApk={downloadingTvApk}
        sendingTvApk={sendingTvApk}
        onBack={() => setShowTvBoxView(false)}
        onDownloadTvApk={onDownloadTvApk}
        onStartSelfShare={onStartSelfShare}
        onSendTvApk={onSendTvApk}
        onCopyText={onCopyText}
      />
    );
  }
  return (
    <div className="space-y-5 max-w-3xl">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-lg font-bold text-white flex items-center gap-2">
            <Settings className="w-5 h-5 text-emerald-400" /> LanGuard Settings
          </h2>
          <p className="text-xs text-slate-400">
            Customize your device name, receive folder, confirmation policy, auto-sorting, and share LanGuard over LAN.
          </p>
        </div>
        <button
          disabled={savingSettings}
          onClick={onSaveSettings}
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
            onClick={onPickReceiveFolder}
            className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 font-semibold flex items-center gap-1.5 shrink-0"
          >
            <FolderOpen className="w-3.5 h-3.5 text-amber-400" /> Change Folder
          </button>
          <button
            onClick={onResetReceiveFolder}
            title="Reset to Downloads/LanGuard Drops"
            className="px-3 py-2 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-300 flex items-center gap-1.5 shrink-0"
          >
            <RotateCcw className="w-3.5 h-3.5" /> Reset
          </button>
        </div>
      </div>

      {/* Share LanGuard Over LAN (Self-Share + QR Code) */}
      <div className="p-4 rounded-xl bg-surface-900 border border-emerald-500/30 space-y-3">
        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-sm font-bold text-white flex items-center gap-2">
              <Share2 className="w-4 h-4 text-emerald-400" /> Share LanGuard App (0 B Internet)
            </div>
            <div className="text-xs text-slate-400 mt-0.5">
              Send LanGuard to a friend who doesn&apos;t have it yet — they scan the QR or open the local link in any browser.
            </div>
          </div>
          <button
            onClick={onToggleSelfShare}
            className={`px-3.5 py-2 rounded-lg text-xs font-semibold flex items-center gap-1.5 shrink-0 transition ${
              snap?.self_share.active
                ? "bg-rose-600 hover:bg-rose-500 text-white"
                : "bg-emerald-600 hover:bg-emerald-500 text-white"
            }`}
          >
            <QrCode className="w-3.5 h-3.5" />
            {snap?.self_share.active ? "Stop Sharing" : "Start LAN Share"}
          </button>
        </div>

        {snap?.self_share.active && (
          <div className="p-3 rounded-xl bg-surface-950 border border-surface-700 flex items-center gap-4">
            {selfShareQr && (
              <img
                src={selfShareQr}
                alt="LanGuard LAN Share QR"
                className="w-32 h-32 rounded-lg bg-white p-1.5 shrink-0"
              />
            )}
            <div className="space-y-2 min-w-0 flex-1">
              <div className="text-xs font-semibold text-emerald-300">
                Live on Local Wi-Fi / LAN
              </div>
              <div className="px-3 py-1.5 rounded bg-surface-900 border border-surface-700 font-mono text-xs text-white truncate">
                {snap.self_share.url}
              </div>
              <div className="text-[11px] text-slate-400">
                Open this link on another PC on the same Wi-Fi/hotspot to download{" "}
                <code className="text-slate-200">{snap.self_share.filename}</code> directly with zero internet.
              </div>
              <button
                onClick={() => onCopyText(snap.self_share.url, "LAN Share URL")}
                className="px-3 py-1 rounded bg-surface-800 hover:bg-surface-700 border border-surface-600 text-[11px] text-slate-200 inline-flex items-center gap-1.5"
              >
                <Copy className="w-3 h-3 text-emerald-400" /> Copy Share Link
              </button>
            </div>
          </div>
        )}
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

      <SettingsTransferSection
        snap={snap}
        settingsDraft={settingsDraft}
        setSettingsDraft={setSettingsDraft}
        onCopyText={onCopyText}
      />

      {/* TV Box App Sub-View Entry */}
      <button
        onClick={() => setShowTvBoxView(true)}
        className="w-full p-4 rounded-xl bg-surface-900 hover:bg-surface-800/80 border border-surface-700 hover:border-amber-500/40 flex items-center justify-between gap-3 text-left transition"
      >
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-lg bg-amber-500/15 border border-amber-400/35 flex items-center justify-center shrink-0">
            <Tv className="w-4 h-4 text-amber-400" />
          </div>
          <div>
            <div className="text-sm font-bold text-white">TV Box App</div>
            <div className="text-xs text-slate-400">Cache APK, QR code &amp; send to TV</div>
          </div>
        </div>
        <ChevronRight className="w-4 h-4 text-slate-400 shrink-0" />
      </button>

      <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 flex items-center justify-between gap-3">
        <div>
          <div className="text-sm font-bold text-white">App Updates</div>
          <div className="text-xs text-slate-400 mt-0.5">
            {snap?.update?.error
              ? snap.update.error
              : snap?.update?.status_msg ?? "Current version: v2.1.1"}
          </div>
        </div>
        <div className="flex items-center gap-2 shrink-0">
          {snap?.update?.available && (
            <button
              disabled={snap.update.downloading}
              onClick={() => api.downloadAndInstallUpdate().catch((e) => notify(String(e), "warn"))}
              className="px-3 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-1.5 transition"
            >
              <Download className="w-3.5 h-3.5" />
              {snap.update.downloading ? `${snap.update.progress_pct}%` : `Update to v${snap.update.available.version}`}
            </button>
          )}
          <button
            disabled={snap?.update?.checking}
            onClick={() => {
              api.checkForUpdates(false).then(() => refreshAll()).catch((e) => notify(String(e), "warn"));
            }}
            className="px-3 py-1.5 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 font-semibold flex items-center gap-1.5 transition"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${snap?.update?.checking ? "animate-spin" : ""}`} />
            Check for Updates
          </button>
        </div>
      </div>

      <div className="pt-2 text-center text-[11px] text-slate-500/70 select-none">
        LanGuard v2.1.1 • by Tammam Jahjah
      </div>
    </div>
  );
}
