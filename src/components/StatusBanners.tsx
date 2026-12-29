import { Download, X, Zap } from "lucide-react";
import { api } from "../api";
import type { BlockedAppEvent, UpdateState } from "../types";
import type { ToastKind } from "../utils/uiTypes";

interface StatusBannersProps {
  smartAuthPrompt: BlockedAppEvent | null;
  update?: UpdateState;
  onSmartAuthPeek: (ev: BlockedAppEvent) => void;
  onDismissSmartAuth: () => void;
  notify: (text: string, kind?: ToastKind) => void;
}

export function StatusBanners({
  smartAuthPrompt,
  update,
  onSmartAuthPeek,
  onDismissSmartAuth,
  notify,
}: StatusBannersProps) {
  return (
    <>
      {smartAuthPrompt && (
        <div className="px-4 py-2 bg-sky-950/80 border-b border-sky-500/40 flex items-center justify-between text-xs">
          <div className="flex items-center gap-2 text-sky-200">
            <Zap className="w-4 h-4 text-sky-400 shrink-0" />
            <span>
              <strong>Smart Auth Detected:</strong>{" "}
              {smartAuthPrompt.launcher_label || smartAuthPrompt.app_name} (
              <code className="text-sky-300">{smartAuthPrompt.app_name}</code>) is running while
              internet is blocked.
            </span>
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={() => onSmartAuthPeek(smartAuthPrompt)}
              className="px-2.5 py-1 rounded bg-sky-600 hover:bg-sky-500 text-white font-semibold"
            >
              Allow 30s App-Only Peek
            </button>
            <button
              onClick={onDismissSmartAuth}
              className="p-1 text-slate-400 hover:text-white"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>
      )}

      {update?.available && (
        <div className="px-4 py-2 bg-emerald-950/80 border-b border-emerald-500/40 flex items-center justify-between text-xs">
          <div className="flex items-center gap-2 text-emerald-200">
            <Download className="w-4 h-4 text-emerald-400 shrink-0" />
            <span>
              <strong>LanGuard v{update.available.version}</strong> is available
              {update.downloading ? ` — ${update.status_msg ?? `Downloading (${update.progress_pct}%)`}` : ""}
            </span>
          </div>
          <button
            disabled={update.downloading}
            onClick={() => {
              api.downloadAndInstallUpdate().catch((e) => notify(String(e), "warn"));
            }}
            className="px-3 py-1 rounded bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white font-semibold transition"
          >
            {update.downloading ? `Downloading ${update.progress_pct}%` : "Download & Update"}
          </button>
        </div>
      )}
    </>
  );
}
