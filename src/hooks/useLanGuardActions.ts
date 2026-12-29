import type React from "react";
import { api } from "../api";
import type {
  AppSettings,
  AppSnapshot,
  BlockedAppEvent,
  GameProfile,
  LanHealthReport,
  PendingIncomingTransfer,
} from "../types";
import type { TabId, ToastKind, TransferFilter } from "../utils/uiTypes";

interface UseLanGuardActionsParams {
  snap: AppSnapshot | null;
  settingsDraft: AppSettings;
  setSnap: (snap: AppSnapshot) => void;
  setHealth: (health: LanHealthReport | null) => void;
  setProfiles: (profiles: GameProfile[]) => void;
  setRefreshing: (refreshing: boolean) => void;
  setUnblockExeInput: (value: string) => void;
  setSmartAuthPrompt: (ev: BlockedAppEvent | null) => void;
  setSettingsDraft: React.Dispatch<React.SetStateAction<AppSettings>>;
  setSavingSettings: (saving: boolean) => void;
  setTab: (tab: TabId) => void;
  setTransferFilter: (filter: TransferFilter) => void;
  refreshAll: () => Promise<void>;
  notify: (text: string, kind?: ToastKind) => void;
}

export function useLanGuardActions(p: UseLanGuardActionsParams) {
  const {
    snap,
    settingsDraft,
    setSnap,
    setHealth,
    setProfiles,
    setRefreshing,
    setUnblockExeInput,
    setSmartAuthPrompt,
    setSettingsDraft,
    setSavingSettings,
    setTab,
    setTransferFilter,
    refreshAll,
    notify,
  } = p;

  const copyText = (text: string, label: string) => {
    navigator.clipboard.writeText(text);
    notify(`Copied ${label}`, "ok");
  };

  const handleManualRefresh = async () => {
    setRefreshing(true);
    try {
      const updated = await api.refreshPeers();
      setSnap(updated);
      const h = await api.runHealthCheck().catch(() => null);
      if (h) setHealth(h);
      notify(
        `Refreshed LAN (${updated.peers.length} peer${updated.peers.length === 1 ? "" : "s"} found)`,
        "ok"
      );
    } catch (e) {
      const msg = String(e);
      if (/access|denied|admin|privilege|0x8032/i.test(msg)) {
        if (
          window.confirm(
            "Blocking internet data (WFP Firewall) requires Administrator mode. Relaunch LanGuard as Administrator now?"
          )
        ) {
          api.relaunchAsAdmin().catch((err) => notify(String(err), "warn"));
          return;
        }
      }
      notify(msg, "warn");
    } finally {
      window.setTimeout(() => setRefreshing(false), 350);
    }
  };

  const handleToggleDataBlock = async () => {
    if (!snap) return;
    try {
      const updated = await api.setLocalDataBlock(!snap.data_blocker_active);
      setSnap(updated);
      notify(
        updated.data_blocker_active
          ? "LAN-Only Data Blocker ENABLED (0 B Internet)."
          : "Full Internet restored.",
        updated.data_blocker_active ? "ok" : "info"
      );
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleEmergencyRestore = async () => {
    try {
      const updated = await api.emergencyRestoreInternet();
      setSnap(updated);
      notify("Emergency Restore complete: WFP rules cleared & full internet restored.", "ok");
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleFixLan = async () => {
    try {
      const msg = await api.fixLanIssues();
      notify(msg, "ok");
      const h = await api.runHealthCheck();
      setHealth(h);
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleUnblockExe = async (exePath: string) => {
    try {
      const updated = await api.unblockGameExe(exePath);
      setSnap(updated);
      setUnblockExeInput("");
      notify(`Ephemeral LAN rule added for ${exePath} (auto-cleans on exit).`, "ok");
      api.getProfiles().then(setProfiles);
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleSmartAuthPeek = async (ev: BlockedAppEvent) => {
    try {
      const updated = await api.triggerLocalAuthPeek(30, ev.app_path);
      setSnap(updated);
      notify(`Granted 30s App-Only Auth Peek to ${ev.app_name}.`, "ok");
      setSmartAuthPrompt(null);
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleAdapterChange = async (e: React.ChangeEvent<HTMLSelectElement>) => {
    const idx = Number(e.target.value);
    if (isNaN(idx)) return;
    try {
      const updated = await api.selectAdapter(idx);
      setSnap(updated);
      notify(`Switched LAN adapter to ${updated.local_ip}`, "ok");
      api.runHealthCheck().then(setHealth).catch(() => {});
    } catch (err) {
      notify(String(err), "warn");
    }
  };

  const handleSaveSettings = async () => {
    if (!settingsDraft.device_name.trim()) {
      notify("Device name cannot be empty.", "warn");
      return;
    }
    setSavingSettings(true);
    try {
      const updated = await api.updateSettings(settingsDraft);
      setSnap(updated);
      setSettingsDraft(updated.settings);
      notify("Settings saved & applied across LAN.", "ok");
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      setSavingSettings(false);
    }
  };

  const handlePickReceiveFolder = async () => {
    try {
      const picked = await api.pickFolder("Select Default Receive Folder");
      if (picked) {
        setSettingsDraft((prev) => ({ ...prev, receive_folder: picked }));
      }
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleResetReceiveFolder = async () => {
    try {
      const updated = await api.resetReceiveFolder();
      setSnap(updated);
      setSettingsDraft(updated.settings);
      notify("Receive folder reset to Downloads/LanGuard Drops.", "ok");
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleToggleSelfShare = async () => {
    try {
      if (snap?.self_share.active) {
        await api.stopSelfShare();
        notify("Stopped local app sharing server.", "info");
      } else {
        const st = await api.startSelfShare();
        notify(`App share live at ${st.url}`, "ok");
      }
      refreshAll();
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleRespondIncoming = async (
    req: PendingIncomingTransfer,
    accept: boolean,
    trustSender = false
  ) => {
    try {
      const updated = await api.respondIncomingTransfer(req.transfer_id, accept, trustSender);
      setSnap(updated);
      if (accept) {
        setTab("files");
        setTransferFilter("receive");
        notify(
          trustSender
            ? `Accepted ${req.filename} & auto-accepting from ${req.sender_name} for 5 min.`
            : `Receiving ${req.filename} from ${req.sender_name}...`,
          "ok"
        );
      } else {
        notify(`Rejected ${req.filename} from ${req.sender_name}.`, "info");
      }
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  return {
    copyText,
    handleManualRefresh,
    handleToggleDataBlock,
    handleEmergencyRestore,
    handleFixLan,
    handleUnblockExe,
    handleSmartAuthPeek,
    handleAdapterChange,
    handleSaveSettings,
    handlePickReceiveFolder,
    handleResetReceiveFolder,
    handleToggleSelfShare,
    handleRespondIncoming,
  };
}
