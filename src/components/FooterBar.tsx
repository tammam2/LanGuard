import { Activity } from "lucide-react";
import type { TrafficStats } from "../types";
import { formatBytesPerSec } from "../utils/format";

export function FooterBar({ traffic }: { traffic?: TrafficStats }) {
  return (
    <footer className="px-4 py-2 bg-surface-900 border-t border-surface-700 flex items-center justify-between text-[11px] text-slate-300">
      <div className="flex items-center gap-4">
        <span className="flex items-center gap-1.5 font-mono">
          <Activity className="w-3.5 h-3.5 text-emerald-400" />
          {traffic?.monitored_adapter ?? "LAN"}:{" "}
          <strong className="text-emerald-300">↓ {formatBytesPerSec(traffic?.rx_bytes_per_sec ?? 0)}</strong>
          <strong className="text-sky-300">↑ {formatBytesPerSec(traffic?.tx_bytes_per_sec ?? 0)}</strong>
        </span>
        {(traffic?.active_transfer_bps ?? 0) > 0 && (
          <span className="font-mono text-amber-300">
            Drop: <strong>{formatBytesPerSec(traffic?.active_transfer_bps ?? 0)}</strong>
          </span>
        )}
        <span className="font-mono">
          Blocked Leaks:{" "}
          <strong className="text-rose-400">{traffic?.total_blocked_attempts ?? 0}</strong>
        </span>
      </div>
      <div className="flex items-center gap-3 text-slate-400">
        <span className="text-emerald-400">● Safety Switch: Active</span>
        <span className="text-slate-500/70 select-none">by Tammam Jahjah</span>
        <span>v2.1.1</span>
      </div>
    </footer>
  );
}
