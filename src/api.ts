import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  AppSnapshot,
  CertInfo,
  FileTransferProgress,
  GameProfile,
  HotspotStatus,
  LanHealthReport,
  SelfShareStatus,
  UpdateInfo,
} from "./types";

export const api = {
  getAppSnapshot: () => invoke<AppSnapshot>("get_app_snapshot"),
  refreshPeers: () => invoke<AppSnapshot>("refresh_peers"),
  selectAdapter: (interfaceIndex: number) =>
    invoke<AppSnapshot>("select_adapter", { interfaceIndex }),
  setUsername: (username: string) => invoke<void>("set_username", { username }),
  updateSettings: (settings: AppSettings) =>
    invoke<AppSnapshot>("update_settings", { settings }),
  resetReceiveFolder: () => invoke<AppSnapshot>("reset_receive_folder"),
  setLocalDataBlock: (enabled: boolean) =>
    invoke<AppSnapshot>("set_local_data_block", { enabled }),
  triggerLocalAuthPeek: (durationSecs: number, appPath?: string | null) =>
    invoke<AppSnapshot>("trigger_local_auth_peek", {
      durationSecs,
      appPath: appPath ?? null,
    }),
  emergencyRestoreInternet: () =>
    invoke<AppSnapshot>("emergency_restore_internet"),
  unblockGameExe: (exePath: string) =>
    invoke<AppSnapshot>("unblock_game_exe", { exePath }),
  runHealthCheck: () => invoke<LanHealthReport>("run_health_check"),
  fixLanIssues: () => invoke<string>("fix_lan_issues"),
  toggleBroadcastRelay: (enabled: boolean) =>
    invoke<AppSnapshot>("toggle_broadcast_relay", { enabled }),
  startHotspot: (ssid: string, password: string, mode: string, band: string) =>
    invoke<HotspotStatus>("start_hotspot", { ssid, password, mode, band }),
  stopHotspot: () => invoke<HotspotStatus>("stop_hotspot"),
  startSelfShare: () => invoke<SelfShareStatus>("start_self_share"),
  stopSelfShare: () => invoke<SelfShareStatus>("stop_self_share"),
  openPingCmd: (ip: string) => invoke<void>("open_ping_cmd", { ip }),
  pickFile: (title?: string, exeOnly?: boolean) =>
    invoke<string | null>("pick_file", {
      title: title ?? null,
      exeOnly: exeOnly ?? false,
    }),
  pickFiles: (title?: string) =>
    invoke<string[]>("pick_files", {
      title: title ?? null,
    }),
  pickFolder: (title?: string) =>
    invoke<string | null>("pick_folder", {
      title: title ?? null,
    }),
  sendFile: (peerIp: string, peerName: string, filePath: string) =>
    invoke<void>("send_file", { peerIp, peerName, filePath }),
  sendFiles: (peerIp: string, peerName: string, filePaths: string[]) =>
    invoke<void>("send_files", { peerIp, peerName, filePaths }),
  sendText: (peerIp: string, peerName: string, text: string) =>
    invoke<void>("send_text", { peerIp, peerName, text }),
  cancelTransfer: (transferId: string) =>
    invoke<void>("cancel_transfer", { transferId }),
  togglePauseTransfer: (transferId: string) =>
    invoke<boolean>("toggle_pause_transfer", { transferId }),
  retryTransfer: (transferId: string) =>
    invoke<void>("retry_transfer", { transferId }),
  clearTransferHistory: () =>
    invoke<FileTransferProgress[]>("clear_transfer_history"),
  respondIncomingTransfer: (
    transferId: string,
    accept: boolean,
    trustSender = false
  ) =>
    invoke<AppSnapshot>("respond_incoming_transfer", {
      transferId,
      accept,
      trustSender,
    }),
  getTransfers: () => invoke<FileTransferProgress[]>("get_transfers"),
  openDropsFolder: () => invoke<string>("open_drops_folder"),
  openFilePath: (path: string) => invoke<void>("open_file_path", { path }),
  getProfiles: () => invoke<GameProfile[]>("get_profiles"),
  saveGameProfile: (
    name: string,
    exePath: string,
    lanPorts: number[],
    needsAuthPeek: boolean,
    authLauncher: string | null
  ) =>
    invoke<GameProfile[]>("save_game_profile", {
      name,
      exePath,
      lanPorts,
      needsAuthPeek,
      authLauncher,
    }),
  deleteGameProfile: (id: string) =>
    invoke<GameProfile[]>("delete_game_profile", { id }),
  pasteClipboardFiles: () => invoke<string[]>("paste_clipboard_files"),
  relaunchAsAdmin: () => invoke<void>("relaunch_as_admin"),
  checkForUpdates: (silent = false) =>
    invoke<UpdateInfo | null>("check_for_updates", { silent }),
  downloadAndInstallUpdate: () => invoke<void>("download_and_install_update"),
  downloadTvApkCache: () => invoke<string>("download_tv_apk_cache"),
  sendTvApk: (peerIp: string, peerName: string) =>
    invoke<string>("send_tv_apk", { peerIp, peerName }),
  trustPeerCert: (peerId: string, fingerprint: string) =>
    invoke<void>("trust_peer_cert", { peerId, fingerprint }),
  removeTrustedPeerCert: (peerId: string) =>
    invoke<void>("remove_trusted_peer_cert", { peerId }),
  getSelfCertInfo: () => invoke<CertInfo>("get_self_cert_info"),
  getBrowserUploadPin: () => invoke<string>("get_browser_upload_pin"),
  focusMainWindow: () => invoke<void>("focus_main_window"),
  closeNotifyPopup: () => invoke<void>("close_notify_popup"),
};
