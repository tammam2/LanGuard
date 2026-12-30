import type React from "react";
import { useEffect, useState } from "react";
import { Copy, Gauge, Lock, ShieldCheck, Upload } from "lucide-react";
import { api } from "../api";
import type { AppSettings, AppSnapshot, CertInfo } from "../types";

interface SettingsTransferSectionProps {
  snap: AppSnapshot | null;
  settingsDraft: AppSettings;
  setSettingsDraft: React.Dispatch<React.SetStateAction<AppSettings>>;
  onCopyText: (text: string, label: string) => void;
}

const SPEED_CAP_OPTIONS: Array<{ label: string; value: number | null }> = [
  { label: "Unlimited", value: null },
  { label: "5 MB/s", value: 5 },
  { label: "10 MB/s", value: 10 },
  { label: "25 MB/s", value: 25 },
  { label: "50 MB/s", value: 50 },
];

const COMPRESSION_OPTIONS: Array<{ id: "auto" | "off"; label: string; desc: string }> = [
  { id: "auto", label: "Auto (Smart)", desc: "Compress text/compressible files, skip media" },
  { id: "off", label: "Off", desc: "Raw stream with zero CPU compression overhead" },
];

function shortFingerprint(fp: string): string {
  const clean = fp.trim();
  if (clean.length <= 16) return clean;
  return `${clean.slice(0, 8)}…${clean.slice(-8)}`;
}

export function SettingsTransferSection({
  snap,
  settingsDraft,
  setSettingsDraft,
  onCopyText,
}: SettingsTransferSectionProps) {
  const [certInfo, setCertInfo] = useState<CertInfo | null>(null);
  const [fetchedPin, setFetchedPin] = useState<string | null>(null);

  const allowLegacy = settingsDraft.allow_legacy_plaintext ?? true;
  const allowUploads = settingsDraft.allow_browser_uploads ?? false;
  const compressionMode = settingsDraft.compression_mode ?? "auto";
  const currentCap = settingsDraft.max_transfer_mbps ?? null;
  const activePin = snap?.browser_upload_pin ?? fetchedPin;

  useEffect(() => {
    let cancelled = false;
    api
      .getSelfCertInfo()
      .then((info) => {
        if (!cancelled) setCertInfo(info);
      })
      .catch(() => {
        if (!cancelled) setCertInfo(null);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!allowUploads || snap?.browser_upload_pin) return;
    let cancelled = false;
    api
      .getBrowserUploadPin()
      .then((pin) => {
        if (!cancelled) setFetchedPin(pin);
      })
      .catch(() => {
        if (!cancelled) setFetchedPin(null);
      });
    return () => {
      cancelled = true;
    };
  }, [allowUploads, snap?.browser_upload_pin]);

  return (
    <div className="space-y-4">
      {/* Speed Cap + Compression */}
      <div className="grid grid-cols-2 gap-4">
        <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
          <div>
            <div className="text-sm font-bold text-white flex items-center gap-1.5">
              <Gauge className="w-4 h-4 text-sky-400" /> Transfer Speed Cap
            </div>
            <div className="text-xs text-slate-400 mt-0.5">
              Limit peak send/receive bandwidth over Wi-Fi so games stay lag-free.
            </div>
          </div>
          <div className="flex flex-wrap gap-1.5 text-xs">
            {SPEED_CAP_OPTIONS.map((opt) => {
              const active = currentCap === opt.value;
              return (
                <button
                  key={opt.label}
                  onClick={() =>
                    setSettingsDraft((prev) => ({ ...prev, max_transfer_mbps: opt.value }))
                  }
                  className={`px-2.5 py-1.5 rounded-lg border font-semibold transition ${
                    active
                      ? "bg-emerald-500/20 border-emerald-500/50 text-emerald-300"
                      : "bg-surface-950 border-surface-700 text-slate-300 hover:border-surface-600"
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
          <div>
            <div className="text-sm font-bold text-white">Compression</div>
            <div className="text-xs text-slate-400 mt-0.5">
              Speed up text/log/save folders on slower Wi-Fi links.
            </div>
          </div>
          <div className="space-y-2 text-xs">
            {COMPRESSION_OPTIONS.map((opt) => {
              const active = compressionMode === opt.id;
              return (
                <button
                  key={opt.id}
                  onClick={() =>
                    setSettingsDraft((prev) => ({ ...prev, compression_mode: opt.id }))
                  }
                  className={`w-full p-2.5 rounded-lg text-left border transition ${
                    active
                      ? "bg-emerald-500/15 border-emerald-500/50 text-white"
                      : "bg-surface-950 border-surface-700 text-slate-300 hover:border-surface-600"
                  }`}
                >
                  <div className="font-semibold">{opt.label}</div>
                  <div className="text-[11px] text-slate-400">{opt.desc}</div>
                </button>
              );
            })}
          </div>
        </div>
      </div>

      {/* LAN TLS Security */}
      <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-sm font-bold text-white flex items-center gap-1.5">
              <Lock className="w-4 h-4 text-emerald-400" /> LAN TLS Security
            </div>
            <div className="text-xs text-slate-400 mt-0.5">
              Encrypts peer-to-peer drops with self-signed ECDSA P-256 TLS.
            </div>
          </div>
          <button
            onClick={() =>
              setSettingsDraft((prev) => ({
                ...prev,
                allow_legacy_plaintext: !(prev.allow_legacy_plaintext ?? true),
              }))
            }
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold border transition flex items-center gap-2 shrink-0 ${
              allowLegacy
                ? "bg-amber-500/20 border-amber-500/50 text-amber-300"
                : "bg-emerald-500/20 border-emerald-500/50 text-emerald-300"
            }`}
          >
            <span>Allow Legacy Plaintext Peers</span>
            <span
              className={`px-2 py-0.5 rounded-full text-[10px] font-bold ${
                allowLegacy ? "bg-amber-500 text-surface-950" : "bg-emerald-500 text-surface-950"
              }`}
            >
              {allowLegacy ? "ON" : "OFF"}
            </span>
          </button>
        </div>

        <div className="p-3 rounded-lg bg-surface-950 border border-surface-800 flex items-center justify-between gap-3 text-xs">
          <div className="flex items-center gap-2 min-w-0">
            <ShieldCheck className="w-4 h-4 text-emerald-400 shrink-0" />
            <div className="min-w-0">
              <div className="text-slate-300">
                Pairing Code:{" "}
                <strong className="font-mono text-emerald-300 tracking-wider">
                  {certInfo?.pairing_code ?? "—"}
                </strong>
              </div>
              <div className="text-[11px] font-mono text-slate-400 truncate">
                Cert FP: {certInfo ? shortFingerprint(certInfo.fingerprint) : "Unavailable"}
              </div>
            </div>
          </div>
          {certInfo && (
            <button
              onClick={() => onCopyText(certInfo.fingerprint, "cert fingerprint")}
              className="px-2.5 py-1 rounded bg-surface-800 hover:bg-surface-700 border border-surface-600 text-[11px] text-slate-200 inline-flex items-center gap-1 shrink-0"
            >
              <Copy className="w-3 h-3 text-emerald-400" /> Copy FP
            </button>
          )}
        </div>
      </div>

      {/* Browser Uploads (Self-Share) */}
      <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-sm font-bold text-white flex items-center gap-1.5">
              <Upload className="w-4 h-4 text-violet-400" /> Browser Uploads (Self-Share)
            </div>
            <div className="text-xs text-slate-400 mt-0.5">
              Allow devices on your Wi-Fi to upload files back to this PC via the share link.
            </div>
          </div>
          <button
            onClick={() =>
              setSettingsDraft((prev) => ({
                ...prev,
                allow_browser_uploads: !(prev.allow_browser_uploads ?? false),
              }))
            }
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold border transition flex items-center gap-2 shrink-0 ${
              allowUploads
                ? "bg-violet-500/20 border-violet-500/50 text-violet-300"
                : "bg-surface-950 border-surface-700 text-slate-400"
            }`}
          >
            <span>Allow Browser Uploads</span>
            <span
              className={`px-2 py-0.5 rounded-full text-[10px] font-bold ${
                allowUploads ? "bg-violet-500 text-surface-950" : "bg-surface-700 text-slate-300"
              }`}
            >
              {allowUploads ? "ON" : "OFF"}
            </span>
          </button>
        </div>

        {allowUploads && (
          <div className="p-3 rounded-lg bg-surface-950 border border-violet-500/30 flex items-center justify-between gap-3 text-xs">
            <div>
              <div className="text-slate-300">
                Session Upload PIN:{" "}
                <strong className="font-mono text-violet-300 text-sm tracking-widest">
                  {activePin ?? "••••"}
                </strong>
              </div>
              <div className="text-[11px] text-slate-400 mt-0.5">
                {snap?.settings.allow_browser_uploads
                  ? "Enter this 4-digit PIN on the browser share page to upload files."
                  : "Click Save Settings above to enable browser uploads with this PIN."}
              </div>
            </div>
            {activePin && (
              <button
                onClick={() => onCopyText(activePin, "upload PIN")}
                className="px-2.5 py-1 rounded bg-surface-800 hover:bg-surface-700 border border-surface-600 text-[11px] text-slate-200 inline-flex items-center gap-1 shrink-0"
              >
                <Copy className="w-3 h-3 text-violet-400" /> Copy PIN
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
