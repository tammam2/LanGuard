import { useCallback, useEffect, useRef, useState } from "react";
import QRCode from "qrcode";
import { api } from "./api";
import { FilesTab } from "./components/FilesTab";
import { FixerTab } from "./components/FixerTab";
import { FooterBar } from "./components/FooterBar";
import { GamesTab } from "./components/GamesTab";
import { IncomingNotifyPopup } from "./components/IncomingNotifyPopup";
import { LobbyTab } from "./components/LobbyTab";
import {
  DragDropOverlay,
  IncomingTransferModal,
  PeerContextMenu,
  ToastBanner,
} from "./components/Overlays";
import { SettingsTab } from "./components/SettingsTab";
import { Sidebar } from "./components/Sidebar";
import { SplashOverlay } from "./components/SplashOverlay";
import { StatusBanners } from "./components/StatusBanners";
import { TopBar } from "./components/TopBar";
import { useDropActions } from "./hooks/useDropActions";
import { useLanGuardActions } from "./hooks/useLanGuardActions";
import { useLanGuardEvents } from "./hooks/useLanGuardEvents";
import { useToast } from "./hooks/useToast";
import type {
  AppSettings,
  AppSnapshot,
  BlockedAppEvent,
  FileTransferProgress,
  GameProfile,
  LanHealthReport,
} from "./types";
import type {
  HotspotBand,
  HotspotMode,
  PeerContextMenuState,
  TabId,
  TransferFilter,
} from "./utils/uiTypes";

export default function App() {
  if (typeof window !== "undefined" && window.location.search.includes("mode=notify")) {
    return <IncomingNotifyPopup />;
  }
  return <MainApp />;
}

function MainApp() {
  const [showSplash, setShowSplash] = useState(true);
  const [tab, setTab] = useState<TabId>("lobby");
  const [transferFilter, setTransferFilter] = useState<TransferFilter>("all");
  const [snap, setSnap] = useState<AppSnapshot | null>(null);
  const [health, setHealth] = useState<LanHealthReport | null>(null);
  const [profiles, setProfiles] = useState<GameProfile[]>([]);
  const [transfers, setTransfers] = useState<FileTransferProgress[]>([]);
  const [refreshing, setRefreshing] = useState(false);
  const [sendingDrop, setSendingDrop] = useState(false);
  const [sendingText, setSendingText] = useState(false);
  const [isDragging, setIsDragging] = useState(false);
  const [expandedBatches, setExpandedBatches] = useState<Record<string, boolean>>({});
  const [selfShareQr, setSelfShareQr] = useState<string | null>(null);
  const [smartAuthPrompt, setSmartAuthPrompt] = useState<BlockedAppEvent | null>(null);
  const [ctxMenu, setCtxMenu] = useState<PeerContextMenuState | null>(null);

  // Forms for Game Unblocker, Profiles, Hotspot, File/Text Drop
  const [unblockExeInput, setUnblockExeInput] = useState("");
  const [newProfName, setNewProfName] = useState("");
  const [newProfExe, setNewProfExe] = useState("");
  const [newProfPorts, setNewProfPorts] = useState("27015");

  const [hotspotSsid, setHotspotSsid] = useState("LanGuard-Direct");
  const [hotspotPass, setHotspotPass] = useState("LanGuard1234");
  const [hotspotMode, setHotspotMode] = useState<HotspotMode>("windows_hotspot");
  const [hotspotBand, setHotspotBand] = useState<HotspotBand>("auto");

  const [dropPeerIp, setDropPeerIp] = useState("");
  const [dropPaths, setDropPaths] = useState<string[]>([]);
  const [dropText, setDropText] = useState("");

  // Settings form state — ref prevents event pushes from overwriting while typing
  const [settingsDraft, setSettingsDraft] = useState<AppSettings>({
    device_name: "",
    receive_folder: null,
    receive_policy: "always_ask",
    duplicate_policy: "auto_rename",
    auto_sort_subfolders: true,
  });
  const settingsInitializedRef = useRef(false);
  const [savingSettings, setSavingSettings] = useState(false);

  const { toast, notify } = useToast();

  const refreshAll = useCallback(async () => {
    try {
      const [s, p, t] = await Promise.all([
        api.getAppSnapshot(),
        api.getProfiles(),
        api.getTransfers(),
      ]);
      setSnap(s);
      setProfiles(p);
      setTransfers(t);
      if (!settingsInitializedRef.current && s.settings) {
        setSettingsDraft(s.settings);
        settingsInitializedRef.current = true;
        if (s.data_blocker_active && s.blocked_apps.length > 0) {
          setSmartAuthPrompt((prev) => prev ?? s.blocked_apps[0]);
        }
      }
    } catch (e) {
      console.error(e);
    }
  }, []);

  useLanGuardEvents({
    refreshAll,
    notify,
    setSnap,
    setHealth,
    setTransfers,
    setSmartAuthPrompt,
    setIsDragging,
    setDropPaths,
    setTab,
    closeCtxMenu: () => setCtxMenu(null),
  });

  // Generate QR code whenever self-share URL becomes active
  useEffect(() => {
    if (snap?.self_share.active && snap.self_share.url) {
      QRCode.toDataURL(snap.self_share.url, {
        width: 180,
        margin: 1,
        color: { dark: "#090d16", light: "#ffffff" },
      })
        .then(setSelfShareQr)
        .catch(() => setSelfShareQr(null));
    } else {
      setSelfShareQr(null);
    }
  }, [snap?.self_share.active, snap?.self_share.url]);

  const actions = useLanGuardActions({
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
  });

  const dropActions = useDropActions({
    snap,
    dropPeerIp,
    dropPaths,
    dropText,
    setDropPaths,
    setDropText,
    setSendingDrop,
    setSendingText,
    setTransferFilter,
    setTransfers,
    notify,
  });

  const activeIncoming = snap?.pending_incoming?.[0] ?? null;

  const openFilesForPeer = (ip: string) => {
    setDropPeerIp(ip);
    setTab("files");
  };

  return (
    <div className="flex flex-col h-screen bg-surface-950 text-slate-100 relative">
      {showSplash && <SplashOverlay onDone={() => setShowSplash(false)} />}
      {isDragging && <DragDropOverlay />}

      <TopBar
        snap={snap}
        onAdapterChange={actions.handleAdapterChange}
        onToggleDataBlock={actions.handleToggleDataBlock}
        setSnap={setSnap}
        notify={notify}
      />

      <StatusBanners
        smartAuthPrompt={smartAuthPrompt}
        update={snap?.update}
        onSmartAuthPeek={actions.handleSmartAuthPeek}
        onDismissSmartAuth={() => setSmartAuthPrompt(null)}
        notify={notify}
      />

      <div className="flex flex-1 overflow-hidden">
        <Sidebar
          tab={tab}
          onSelectTab={setTab}
          peerCount={snap?.peers.length ?? 0}
          blockedAppCount={snap?.blocked_apps.length ?? 0}
          warningCount={health?.warnings.length ?? 0}
          transferCount={transfers.length}
          onFixLan={actions.handleFixLan}
          onEmergencyRestore={actions.handleEmergencyRestore}
        />

        <main className="flex-1 overflow-y-auto p-5">
          {tab === "lobby" && (
            <LobbyTab
              snap={snap}
              refreshing={refreshing}
              onManualRefresh={actions.handleManualRefresh}
              onCopyText={actions.copyText}
              onOpenContextMenu={(x, y, peer) => setCtxMenu({ x, y, peer })}
              onSendToPeer={openFilesForPeer}
            />
          )}

          {tab === "games" && (
            <GamesTab
              snap={snap}
              profiles={profiles}
              unblockExeInput={unblockExeInput}
              newProfName={newProfName}
              newProfExe={newProfExe}
              newProfPorts={newProfPorts}
              setUnblockExeInput={setUnblockExeInput}
              setNewProfName={setNewProfName}
              setNewProfExe={setNewProfExe}
              setNewProfPorts={setNewProfPorts}
              setProfiles={setProfiles}
              setSnap={setSnap}
              onUnblockExe={actions.handleUnblockExe}
              onSmartAuthPeek={actions.handleSmartAuthPeek}
              notify={notify}
            />
          )}

          {tab === "fixer" && (
            <FixerTab
              snap={snap}
              health={health}
              hotspotSsid={hotspotSsid}
              hotspotPass={hotspotPass}
              hotspotMode={hotspotMode}
              hotspotBand={hotspotBand}
              setHotspotSsid={setHotspotSsid}
              setHotspotPass={setHotspotPass}
              setHotspotMode={setHotspotMode}
              setHotspotBand={setHotspotBand}
              setHealth={setHealth}
              setSnap={setSnap}
              onFixLan={actions.handleFixLan}
              refreshAll={refreshAll}
              notify={notify}
            />
          )}

          {tab === "files" && (
            <FilesTab
              snap={snap}
              transfers={transfers}
              transferFilter={transferFilter}
              expandedBatches={expandedBatches}
              dropPeerIp={dropPeerIp}
              dropPaths={dropPaths}
              dropText={dropText}
              sendingDrop={sendingDrop}
              sendingText={sendingText}
              setTransferFilter={setTransferFilter}
              setExpandedBatches={setExpandedBatches}
              setDropPeerIp={setDropPeerIp}
              setDropPaths={setDropPaths}
              setDropText={setDropText}
              onPickDropFiles={dropActions.handlePickDropFiles}
              onPickDropFolder={dropActions.handlePickDropFolder}
              onSendDrop={dropActions.handleSendDrop}
              onSendTextDrop={dropActions.handleSendTextDrop}
              onPasteClipboard={dropActions.handlePasteClipboard}
              onCancelTransfer={dropActions.handleCancelTransfer}
              onClearHistory={dropActions.handleClearHistory}
              onCopyText={actions.copyText}
              refreshAll={refreshAll}
              notify={notify}
            />
          )}

          {tab === "settings" && (
            <SettingsTab
              snap={snap}
              peers={snap?.peers ?? []}
              settingsDraft={settingsDraft}
              savingSettings={savingSettings}
              selfShareQr={selfShareQr}
              downloadingTvApk={dropActions.downloadingTvApk}
              sendingTvApk={dropActions.sendingTvApk}
              setSettingsDraft={setSettingsDraft}
              onSaveSettings={actions.handleSaveSettings}
              onPickReceiveFolder={actions.handlePickReceiveFolder}
              onResetReceiveFolder={actions.handleResetReceiveFolder}
              onToggleSelfShare={actions.handleToggleSelfShare}
              onStartSelfShare={() => {
                if (!snap?.self_share.active) actions.handleToggleSelfShare();
              }}
              onDownloadTvApk={dropActions.handleDownloadTvApk}
              onSendTvApk={dropActions.handleSendTvApk}
              onCopyText={actions.copyText}
              refreshAll={refreshAll}
              notify={notify}
            />
          )}
        </main>
      </div>

      <FooterBar traffic={snap?.traffic} />

      {activeIncoming && (
        <IncomingTransferModal
          incoming={activeIncoming}
          onRespond={actions.handleRespondIncoming}
        />
      )}

      {ctxMenu && (
        <PeerContextMenu
          ctxMenu={ctxMenu}
          onCopyIp={actions.copyText}
          onSendFile={openFilesForPeer}
        />
      )}

      {toast && <ToastBanner toast={toast} />}
    </div>
  );
}
