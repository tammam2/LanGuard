import { useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api } from "../api";
import type {
  AppSnapshot,
  BlockedAppEvent,
  FileTransferProgress,
  LanHealthReport,
  PendingIncomingTransfer,
} from "../types";
import { pathLeaf } from "../utils/format";
import type { TabId, ToastKind } from "../utils/uiTypes";

interface UseLanGuardEventsOptions {
  refreshAll: () => Promise<void>;
  notify: (text: string, kind?: ToastKind) => void;
  setSnap: (snap: AppSnapshot) => void;
  setHealth: (health: LanHealthReport) => void;
  setTransfers: (transfers: FileTransferProgress[]) => void;
  setSmartAuthPrompt: (ev: BlockedAppEvent | null) => void;
  setIsDragging: (dragging: boolean) => void;
  setDropPaths: (paths: string[]) => void;
  setTab: (tab: TabId) => void;
  closeCtxMenu: () => void;
}

export function useLanGuardEvents(options: UseLanGuardEventsOptions) {
  const optionsRef = useRef(options);
  optionsRef.current = options;

  useEffect(() => {
    let inFlight = false;
    let pendingRefresh = false;
    let coalesceTimer: number | null = null;

    const handleReadyPaths = (paths: string[] | null | undefined, isPaste: boolean) => {
      if (!paths || paths.length === 0) return;
      const opts = optionsRef.current;
      opts.setDropPaths(paths);
      opts.setTab("files");
      if (isPaste) {
        opts.notify(
          paths.length === 1
            ? `Pasted: ${pathLeaf(paths[0])}`
            : `Pasted ${paths.length} items from clipboard!`,
          "ok"
        );
      } else {
        opts.notify(
          paths.length === 1
            ? `Ready to send: ${pathLeaf(paths[0])}`
            : `Ready to send ${paths.length} dropped items!`,
          "ok"
        );
      }
    };

    const safeRefresh = () => {
      if (document.hidden) return;
      if (inFlight) {
        pendingRefresh = true;
        return;
      }
      inFlight = true;
      optionsRef.current.refreshAll().finally(() => {
        inFlight = false;
        if (pendingRefresh && !document.hidden) {
          pendingRefresh = false;
          scheduleRefresh();
        }
      });
    };

    const scheduleRefresh = () => {
      if (document.hidden || coalesceTimer !== null) return;
      coalesceTimer = window.setTimeout(() => {
        coalesceTimer = null;
        safeRefresh();
      }, 200);
    };

    safeRefresh();
    api.runHealthCheck().then((h) => optionsRef.current.setHealth(h)).catch(() => {});

    const onVisibility = () => {
      if (!document.hidden) safeRefresh();
    };
    document.addEventListener("visibilitychange", onVisibility);

    // 100% event-driven via Rust languard://state pushes (zero frontend polling!)
    const onWindowClick = () => optionsRef.current.closeCtxMenu();
    window.addEventListener("click", onWindowClick);

    const handleGlobalKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") {
        const tag = (e.target as HTMLElement | null)?.tagName?.toLowerCase();
        if (tag === "input" || tag === "textarea") return;
        api
          .pasteClipboardFiles()
          .then((paths) => handleReadyPaths(paths, true))
          .catch(() => {});
      }
    };
    window.addEventListener("keydown", handleGlobalKeyDown);

    const unsubs: Array<Promise<() => void>> = [
      listen("languard://state", () => {
        scheduleRefresh();
      }),
      listen<PendingIncomingTransfer>("languard://incoming", () => {
        safeRefresh();
      }),
      listen("languard://pending-cleared", () => {
        safeRefresh();
      }),
      listen<{ message: string; is_error: boolean }>("languard://toast", (ev) => {
        optionsRef.current.notify(ev.payload.message, ev.payload.is_error ? "warn" : "ok");
      }),
      listen<BlockedAppEvent>("languard://smart-auth", (ev) => {
        optionsRef.current.setSmartAuthPrompt(ev.payload);
      }),
      listen<BlockedAppEvent>("smart-auth-detected", (ev) => {
        optionsRef.current.setSmartAuthPrompt(ev.payload);
      }),
      listen<string>("failsafe-triggered", (ev) => {
        optionsRef.current.notify(ev.payload, "warn");
        optionsRef.current.refreshAll();
      }),
      listen<FileTransferProgress>("file-transfer-progress", () => {
        api.getTransfers().then((t) => optionsRef.current.setTransfers(t)).catch(() => {});
      }),
      listen<PendingIncomingTransfer>("incoming-transfer-request", () => {
        api.getAppSnapshot().then((s) => optionsRef.current.setSnap(s)).catch(() => {});
      }),
      listen("incoming-transfer-updated", () => {
        api.getAppSnapshot().then((s) => optionsRef.current.setSnap(s)).catch(() => {});
      }),
      listen<string[]>("native-files-dropped", (ev) => {
        optionsRef.current.setIsDragging(false);
        handleReadyPaths(ev.payload, false);
      }),
    ];

    // Native OS Drag-and-Drop (single file, multiple files, or whole folder)
    const dragUnsub = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "over" || event.payload.type === "enter") {
        optionsRef.current.setIsDragging(true);
      } else if (event.payload.type === "leave") {
        optionsRef.current.setIsDragging(false);
      } else if (event.payload.type === "drop") {
        optionsRef.current.setIsDragging(false);
        handleReadyPaths(event.payload.paths, false);
      }
    });
    unsubs.push(dragUnsub);

    return () => {
      if (coalesceTimer !== null) window.clearTimeout(coalesceTimer);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("click", onWindowClick);
      window.removeEventListener("keydown", handleGlobalKeyDown);
      unsubs.forEach((p) => p.then((u) => u()));
    };
  }, []);
}
