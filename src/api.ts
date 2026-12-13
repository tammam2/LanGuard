import { invoke } from "@tauri-apps/api/core";
import type {
  FileTransferProgress,
  GameProfile,
  HotspotStatus,
  LanHealthReport,
  RoomSnapshot,
} from "./types";

export const api = {
  getRoomSnapshot: () => invoke<RoomSnapshot>("get_room_snapshot"),
  setUsername: (username: string) => invoke<void>("set_username", { username }),
  setLocalDataBlock: (enabled: boolean) =>
    invoke<RoomSnapshot>("set_local_data_block", { enabled }),
  triggerLocalAuthPeek: (durationSecs: number, appPath?: string | null) =>
    invoke<RoomSnapshot>("trigger_local_auth_peek", {
      durationSecs,
      appPath: appPath ?? null,
    }),
  emergencyRestoreInternet: () =>
    invoke<RoomSnapshot>("emergency_restore_internet"),
  startHostRoom: (
    roomName: string,
    pin: string,
    blockHostInternet: boolean
  ) =>
    invoke<RoomSnapshot>("start_host_room", {
      roomName,
      pin,
      blockHostInternet,
    }),
  joinRoom: (hostIp: string, pin: string) =>
    invoke<RoomSnapshot>("join_room", { hostIp, pin }),
  leaveRoom: () => invoke<RoomSnapshot>("leave_room"),
  hostSetPeerPolicy: (
    peerId: string,
    mode: string,
    durationSecs?: number,
    appPath?: string,
    maxMb?: number
  ) =>
    invoke<RoomSnapshot>("host_set_peer_policy", {
      peerId,
      mode,
      durationSecs: durationSecs ?? null,
      appPath: appPath ?? null,
      maxMb: maxMb ?? null,
    }),
  hostRespondRequest: (
    requestId: string,
    approved: boolean,
    appOnly: boolean,
    durationSecs: number,
    maxMb?: number
  ) =>
    invoke<RoomSnapshot>("host_respond_request", {
      requestId,
      approved,
      appOnly,
      durationSecs,
      maxMb: maxMb ?? null,
    }),
  hostKickPeer: (peerId: string) =>
    invoke<RoomSnapshot>("host_kick_peer", { peerId }),
  clientRequestAccess: (
    appName: string | null,
    appPath: string | null,
    durationSecs: number,
    maxMb: number | null,
    reason: string
  ) =>
    invoke<string>("client_request_access", {
      appName,
      appPath,
      durationSecs,
      maxMb,
      reason,
    }),
  unblockGameExe: (exePath: string) =>
    invoke<RoomSnapshot>("unblock_game_exe", { exePath }),
  runHealthCheck: () => invoke<LanHealthReport>("run_health_check"),
  fixLanIssues: () => invoke<string>("fix_lan_issues"),
  toggleBroadcastRelay: (enabled: boolean) =>
    invoke<RoomSnapshot>("toggle_broadcast_relay", { enabled }),
  startHotspot: (ssid: string, password: string) =>
    invoke<HotspotStatus>("start_hotspot", { ssid, password }),
  stopHotspot: () => invoke<HotspotStatus>("stop_hotspot"),
  openPingCmd: (ip: string) => invoke<void>("open_ping_cmd", { ip }),
  sendFile: (peerIp: string, peerName: string, filePath: string) =>
    invoke<FileTransferProgress>("send_file", { peerIp, peerName, filePath }),
  getTransfers: () => invoke<FileTransferProgress[]>("get_transfers"),
  openDropsFolder: () => invoke<string>("open_drops_folder"),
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
};
