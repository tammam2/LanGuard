import { CheckCircle2, Wifi, Wrench } from "lucide-react";
import { api } from "../api";
import type { AppSnapshot, LanHealthReport } from "../types";
import type { HotspotBand, HotspotMode, ToastKind } from "../utils/uiTypes";

interface FixerTabProps {
  snap: AppSnapshot | null;
  health: LanHealthReport | null;
  hotspotSsid: string;
  hotspotPass: string;
  hotspotMode: HotspotMode;
  hotspotBand: HotspotBand;
  setHotspotSsid: (value: string) => void;
  setHotspotPass: (value: string) => void;
  setHotspotMode: (value: HotspotMode) => void;
  setHotspotBand: (value: HotspotBand) => void;
  setHealth: (health: LanHealthReport) => void;
  setSnap: (snap: AppSnapshot) => void;
  onFixLan: () => void;
  refreshAll: () => Promise<void>;
  notify: (text: string, kind?: ToastKind) => void;
}

export function FixerTab({
  snap,
  health,
  hotspotSsid,
  hotspotPass,
  hotspotMode,
  hotspotBand,
  setHotspotSsid,
  setHotspotPass,
  setHotspotMode,
  setHotspotBand,
  setHealth,
  setSnap,
  onFixLan,
  refreshAll,
  notify,
}: FixerTabProps) {
  return (
    <div className="space-y-5">
      <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-4">
        <div className="flex items-center justify-between">
          <div>
            <h3 className="text-sm font-bold text-white flex items-center gap-2">
              <Wrench className="w-4 h-4 text-emerald-400" /> Auto LAN Connection Fixer
            </h3>
            <p className="text-xs text-slate-400">
              Switches Public Wi-Fi to Private, sets physical adapter Metric to 1 (bypassing Radmin/ProtonVPN/WSL), and enables temporary 2-way Ping + LAN rules. Auto-restores on exit.
            </p>
          </div>
          <div className="flex gap-2">
            <button
              onClick={async () => {
                setHealth(await api.runHealthCheck());
                notify("LAN health check refreshed.", "info");
              }}
              className="px-3 py-1.5 rounded-lg bg-surface-800 hover:bg-surface-700 border border-surface-600 text-xs"
            >
              Re-Scan
            </button>
            <button
              onClick={onFixLan}
              className="px-3.5 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold"
            >
              Fix All LAN Issues
            </button>
          </div>
        </div>

        {health && (
          <div className="grid grid-cols-3 gap-3 text-xs">
            <div className="p-3 rounded-lg bg-surface-800 border border-surface-700">
              <div className="text-slate-400 text-[11px]">Selected Physical Adapter</div>
              <div className="font-semibold text-white mt-0.5">
                {health.adapter?.name ?? "None"}
              </div>
              <div className="font-mono text-[11px] text-emerald-400">
                {health.adapter?.ip ?? "—"}
              </div>
            </div>
            <div className="p-3 rounded-lg bg-surface-800 border border-surface-700">
              <div className="text-slate-400 text-[11px]">Network Profile</div>
              <div
                className={`font-semibold mt-0.5 ${
                  health.is_private_network ? "text-emerald-400" : "text-amber-400"
                }`}
              >
                {health.adapter?.network_category ?? "Unknown"}
              </div>
              <div className="text-[11px] text-slate-400">Needs Private for 2-way Ping/LAN</div>
            </div>
            <div className="p-3 rounded-lg bg-surface-800 border border-surface-700">
              <div className="text-slate-400 text-[11px]">Adapter Priority Metric</div>
              <div
                className={`font-semibold mt-0.5 ${
                  health.metric_optimized ? "text-emerald-400" : "text-amber-400"
                }`}
              >
                Metric: {health.adapter?.interface_metric ?? "—"}
              </div>
              <div className="text-[11px] text-slate-400">Target: 1 (Beats Radmin/Proton/WSL)</div>
            </div>
          </div>
        )}

        {health && health.warnings.length > 0 && (
          <div className="space-y-1.5">
            {health.warnings.map((w, i) => (
              <div
                key={i}
                className="px-3 py-2 rounded-lg bg-amber-500/10 border border-amber-500/30 text-amber-200 text-xs"
              >
                ⚠ {w}
              </div>
            ))}
          </div>
        )}

        <div className="pt-3 border-t border-surface-700 flex items-center justify-between">
          <div>
            <div className="text-xs font-semibold text-white">LAN Broadcast Relay (Stubborn Game Fixer)</div>
            <div className="text-[11px] text-slate-400">
              Rebroadcasts Minecraft &amp; older LAN game discovery packets directly onto your real Wi-Fi subnet.
            </div>
          </div>
          <button
            onClick={async () => {
              const next = !(snap?.broadcast_relay_active ?? false);
              setSnap(await api.toggleBroadcastRelay(next));
              notify(next ? "LAN Broadcast Relay enabled." : "LAN Broadcast Relay off.", "info");
            }}
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold border ${
              snap?.broadcast_relay_active
                ? "bg-emerald-500/20 border-emerald-500/40 text-emerald-300"
                : "bg-surface-800 border-surface-600 text-slate-300"
            }`}
          >
            {snap?.broadcast_relay_active ? "Relay ON" : "Relay OFF"}
          </button>
        </div>
      </div>

      <div className="p-4 rounded-xl bg-surface-900 border border-surface-700 space-y-3">
        <div>
          <h3 className="text-sm font-bold text-white flex items-center gap-2">
            <Wifi className="w-4 h-4 text-sky-400" /> Laptop PC Hotspot (2.4 GHz / 5 GHz &amp; Offline Direct)
          </h3>
          <p className="text-xs text-slate-400">
            Use <strong>Windows Mobile Hotspot</strong> for standard WPA2 passwords (no WPS PIN prompt on other laptops) and 2.4/5 GHz band choice. Use <strong>Offline Wi-Fi Direct</strong> when your laptop has zero internet connection.
          </p>
        </div>

        <div className="grid grid-cols-2 gap-3 text-xs">
          <div className="space-y-1">
            <label className="text-[11px] text-slate-400 font-medium">Hotspot Mode</label>
            <select
              value={hotspotMode}
              onChange={(e) => setHotspotMode(e.target.value as HotspotMode)}
              disabled={snap?.hotspot.active}
              className="w-full px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
            >
              <option value="windows_hotspot">
                Windows Mobile Hotspot (2.4 / 5 GHz, No WPS PIN)
              </option>
              <option value="offline_direct">
                Offline Wi-Fi Direct AP (Zero Internet Needed)
              </option>
            </select>
          </div>
          <div className="space-y-1">
            <label className="text-[11px] text-slate-400 font-medium">
              Wi-Fi Frequency Band
            </label>
            <select
              value={hotspotBand}
              onChange={(e) => setHotspotBand(e.target.value as HotspotBand)}
              disabled={snap?.hotspot.active || hotspotMode === "offline_direct"}
              className="w-full px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white disabled:opacity-50"
            >
              <option value="auto">Auto (Let Wi-Fi card choose)</option>
              <option value="2.4ghz">2.4 GHz (Best compatibility &amp; range)</option>
              <option value="5ghz">5 GHz (Fastest LAN &amp; game transfers)</option>
            </select>
          </div>
        </div>

        <div className="grid grid-cols-3 gap-3">
          <input
            value={hotspotSsid}
            onChange={(e) => setHotspotSsid(e.target.value)}
            disabled={snap?.hotspot.active}
            placeholder="Hotspot SSID"
            className="px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
          />
          <input
            value={hotspotPass}
            onChange={(e) => setHotspotPass(e.target.value)}
            disabled={snap?.hotspot.active}
            placeholder="WPA2 Password (8+ chars)"
            className="px-3 py-2 rounded-lg bg-surface-950 border border-surface-700 text-xs text-white"
          />
          {snap?.hotspot.active ? (
            <button
              onClick={async () => {
                await api.stopHotspot();
                refreshAll();
                notify("PC Hotspot stopped.", "info");
              }}
              className="px-4 py-2 rounded-lg bg-rose-600 hover:bg-rose-500 text-white text-xs font-semibold"
            >
              Stop Hotspot
            </button>
          ) : (
            <button
              onClick={async () => {
                try {
                  const st = await api.startHotspot(
                    hotspotSsid,
                    hotspotPass,
                    hotspotMode,
                    hotspotBand
                  );
                  refreshAll();
                  notify(st.message, "ok");
                } catch (e) {
                  notify(String(e), "warn");
                }
              }}
              className="px-4 py-2 rounded-lg bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold"
            >
              Start Hotspot
            </button>
          )}
        </div>

        {hotspotMode === "offline_direct" && (
          <div className="px-3 py-2 rounded-lg bg-sky-950/60 border border-sky-500/30 text-sky-200 text-[11px]">
            <strong>Laptop tip:</strong> Offline Wi-Fi Direct suppresses WPS discovery. If another Windows laptop still shows a PIN box, click <strong>&quot;Connect using a security key instead&quot;</strong> under the PIN box and type the WPA2 password.
          </div>
        )}

        {snap?.hotspot.active && (
          <div className="px-3 py-2 rounded-lg bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 text-xs flex items-center justify-between gap-2">
            <span className="flex items-center gap-2">
              <CheckCircle2 className="w-4 h-4 shrink-0" /> Broadcasting:{" "}
              <strong>{snap.hotspot.ssid}</strong> • Password:{" "}
              <code className="text-white">{snap.hotspot.password}</code>
            </span>
            <span className="text-[11px] font-mono px-2 py-0.5 rounded bg-emerald-950/80 border border-emerald-500/30">
              {snap.hotspot.mode === "windows_hotspot" ? "Windows Hotspot" : "Offline Direct"} •{" "}
              {snap.hotspot.band.toUpperCase()}
            </span>
          </div>
        )}
      </div>
    </div>
  );
}
