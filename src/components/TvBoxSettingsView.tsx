import { useEffect, useState } from "react";
import QRCode from "qrcode";
import { ArrowLeft, Copy, Download, QrCode, Send, Tv } from "lucide-react";
import type { AppSnapshot, PeerInfo } from "../types";
import { getPeerBadgeClasses, getPeerDeviceBadge } from "../utils/format";

interface TvBoxSettingsViewProps {
  snap: AppSnapshot | null;
  peers: PeerInfo[];
  downloadingTvApk: boolean;
  sendingTvApk: boolean;
  onBack: () => void;
  onDownloadTvApk: () => void;
  onStartSelfShare: () => void;
  onSendTvApk: (peerIp: string, peerName: string) => void;
  onCopyText: (text: string, label: string) => void;
}

export function TvBoxSettingsView({
  snap,
  peers,
  downloadingTvApk,
  sendingTvApk,
  onBack,
  onDownloadTvApk,
  onStartSelfShare,
  onSendTvApk,
  onCopyText,
}: TvBoxSettingsViewProps) {
  const [tvQr, setTvQr] = useState<string | null>(null);

  const tvUrl =
    snap?.self_share.active && snap.self_share.url
      ? `${snap.self_share.url.replace(/\/+$/, "")}/tv`
      : "";

  useEffect(() => {
    let cancelled = false;
    if (tvUrl) {
      QRCode.toDataURL(tvUrl, {
        width: 180,
        margin: 1,
        color: { dark: "#090d16", light: "#ffffff" },
      })
        .then((dataUrl) => {
          if (!cancelled) setTvQr(dataUrl);
        })
        .catch(() => {
          if (!cancelled) setTvQr(null);
        });
    } else {
      setTvQr(null);
    }
    return () => {
      cancelled = true;
    };
  }, [tvUrl]);

  const sortedPeers = [...peers].sort((a, b) => {
    const aTv = getPeerDeviceBadge(a) === "TV" ? 0 : 1;
    const bTv = getPeerDeviceBadge(b) === "TV" ? 0 : 1;
    return aTv - bTv;
  });

  return (
    <div className="space-y-5 max-w-3xl">
      <div className="space-y-2">
        <button
          onClick={onBack}
          className="px-3 py-1.5 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs text-slate-200 font-semibold inline-flex items-center gap-1.5 transition"
        >
          <ArrowLeft className="w-3.5 h-3.5" /> Back to Settings
        </button>
        <div>
          <h2 className="text-lg font-bold text-white flex items-center gap-2">
            <Tv className="w-5 h-5 text-amber-400" /> TV Box App (LanGuard TV)
          </h2>
          <p className="text-xs text-slate-400 mt-0.5">
            Dedicated D-pad edition for MXQ 4K &amp; Android 5.0+ TV boxes (separate APK:{" "}
            <code className="text-amber-300">com.languard.drop.tv</code>).
          </p>
        </div>
      </div>

      {/* Cache / Download TV APK */}
      <div className="p-4 rounded-xl bg-surface-900 border border-amber-500/30 flex items-center justify-between gap-3">
        <div>
          <div className="text-sm font-bold text-white">Cache Latest TV APK</div>
          <div className="text-xs text-slate-400 mt-0.5">
            Downloads the newest <code className="text-amber-300">LanGuard-TV-v*.apk</code> from
            GitHub so your LAN share server and direct peer sends work offline.
          </div>
        </div>
        <button
          disabled={downloadingTvApk}
          onClick={onDownloadTvApk}
          className="px-3.5 py-2 rounded-lg bg-amber-500/20 hover:bg-amber-500/35 border border-amber-400/40 text-amber-300 text-xs font-semibold flex items-center gap-1.5 shrink-0 disabled:opacity-50 transition"
        >
          <Download className="w-3.5 h-3.5" />
          {downloadingTvApk ? "Downloading..." : "Download TV APK"}
        </button>
      </div>

      {/* Dedicated TV QR Code */}
      <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
        <div>
          <div className="text-sm font-bold text-white flex items-center gap-2">
            <QrCode className="w-4 h-4 text-emerald-400" /> TV Box Browser Download &amp; QR
          </div>
          <div className="text-xs text-slate-400 mt-0.5">
            Open this dedicated <code className="text-emerald-300">/tv</code> link in your TV box
            browser or scan the QR code to install LanGuard TV over Wi-Fi (0 B internet).
          </div>
        </div>

        {snap?.self_share.active && tvUrl ? (
          <div className="p-3 rounded-xl bg-surface-950 border border-surface-700 flex items-center gap-4">
            {tvQr && (
              <img
                src={tvQr}
                alt="LanGuard TV Download QR"
                className="w-32 h-32 rounded-lg bg-white p-1.5 shrink-0"
              />
            )}
            <div className="space-y-2 min-w-0 flex-1">
              <div className="text-xs font-semibold text-amber-300">
                TV Box Download Page Live
              </div>
              <div className="px-3 py-1.5 rounded bg-surface-900 border border-surface-700 font-mono text-xs text-white truncate">
                {tvUrl}
              </div>
              <div className="text-[11px] text-slate-400">
                Make sure the TV APK is cached above before downloading on the TV box.
              </div>
              <button
                onClick={() => onCopyText(tvUrl, "TV Share URL")}
                className="px-3 py-1 rounded bg-surface-800 hover:bg-surface-700 border border-surface-600 text-[11px] text-slate-200 inline-flex items-center gap-1.5"
              >
                <Copy className="w-3 h-3 text-emerald-400" /> Copy /tv URL
              </button>
            </div>
          </div>
        ) : (
          <button
            onClick={onStartSelfShare}
            className="px-3.5 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold inline-flex items-center gap-1.5 transition"
          >
            <QrCode className="w-3.5 h-3.5" /> Start TV Share Server &amp; QR
          </button>
        )}
      </div>

      {/* Send TV APK to Peer */}
      <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
        <div>
          <div className="text-sm font-bold text-white">Send TV APK to Peer</div>
          <div className="text-xs text-slate-400 mt-0.5">
            Push the cached TV APK directly over LAN to update a TV box or send it to a phone.
            TV peers are listed first.
          </div>
        </div>

        {sortedPeers.length === 0 ? (
          <div className="p-4 rounded-lg bg-surface-950 border border-surface-800 text-center text-xs text-slate-400">
            No LAN peers discovered yet. Open LanGuard on your TV box or phone on the same Wi-Fi,
            then refresh from Lobby.
          </div>
        ) : (
          <div className="space-y-2">
            {sortedPeers.map((peer) => {
              const badge = getPeerDeviceBadge(peer);
              return (
                <div
                  key={peer.peer_id}
                  className="px-3 py-2.5 rounded-lg bg-surface-950 border border-surface-800 flex items-center justify-between gap-3 text-xs"
                >
                  <div className="min-w-0">
                    <div className="font-semibold text-white flex items-center gap-1.5">
                      <span className="w-2 h-2 rounded-full bg-emerald-400 shrink-0" />
                      <span className="truncate">{peer.username}</span>
                      <span
                        className={`px-1.5 py-0.5 rounded text-[10px] font-bold leading-none shrink-0 ${getPeerBadgeClasses(badge)}`}
                      >
                        {badge}
                      </span>
                    </div>
                    <div className="text-[11px] font-mono text-slate-400 mt-0.5">
                      {peer.ip} • {peer.hostname}
                    </div>
                  </div>
                  <button
                    disabled={sendingTvApk}
                    onClick={() => onSendTvApk(peer.ip, peer.username)}
                    className={`px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 shrink-0 disabled:opacity-50 transition ${
                      badge === "TV"
                        ? "bg-amber-500/20 hover:bg-amber-500/35 border border-amber-400/40 text-amber-300"
                        : "bg-surface-800 hover:bg-surface-700 border border-surface-600 text-slate-200"
                    }`}
                  >
                    <Send className="w-3 h-3" />
                    {sendingTvApk ? "Sending..." : "Send TV APK"}
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
