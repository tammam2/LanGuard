export type RoomRole = "standalone" | "host" | "client";

export type InternetPolicy =
  | { mode: "block_all" }
  | { mode: "full_internet" }
  | { mode: "timed_peek"; until_unix: number; max_mb?: number | null }
  | {
      mode: "app_whitelist";
      apps: string[];
      until_unix?: number | null;
      max_mb?: number | null;
    };

export interface ActiveGameServer {
  game_name: string;
  ip: string;
  port: number;
  protocol: string;
}

export interface PeerInfo {
  peer_id: string;
  username: string;
  hostname: string;
  ip: string;
  role: RoomRole;
  room_name?: string | null;
  ping_ms?: number | null;
  jitter_ms?: number | null;
  packet_loss_pct: number;
  data_blocked: boolean;
  policy: InternetPolicy;
  active_games: ActiveGameServer[];
  last_seen_unix: number;
  connected_to_host: boolean;
}

export interface AccessRequest {
  id: string;
  peer_id: string;
  username: string;
  peer_ip: string;
  app_name?: string | null;
  app_path?: string | null;
  duration_secs: number;
  max_mb?: number | null;
  reason: string;
  created_unix: number;
  status: string;
}

export interface BlockedAppEvent {
  id: string;
  app_name: string;
  app_path: string;
  is_known_launcher: boolean;
  launcher_label?: string | null;
  blocked_count: number;
  last_seen_unix: number;
}

export interface GameProfile {
  id: string;
  name: string;
  exe_path: string;
  lan_ports: number[];
  needs_auth_peek: boolean;
  auth_launcher?: string | null;
  unblocked_in_session: boolean;
}

export interface NetworkAdapterInfo {
  name: string;
  interface_index: number;
  ip: string;
  subnet_prefix: number;
  gateway?: string | null;
  ssid?: string | null;
  network_category: string;
  interface_metric: number;
  is_wifi: boolean;
}

export interface LanHealthReport {
  adapter?: NetworkAdapterInfo | null;
  is_private_network: boolean;
  metric_optimized: boolean;
  ap_isolation_suspected: boolean;
  warnings: string[];
  summary: string;
}

export interface TrafficStats {
  lan_bytes_per_sec: number;
  internet_bytes_per_sec: number;
  total_lan_bytes: number;
  total_blocked_attempts: number;
  data_blocker_active: boolean;
  failsafe_armed: boolean;
  locked_ssid?: string | null;
}

export interface FileTransferProgress {
  transfer_id: string;
  filename: string;
  peer_name: string;
  peer_ip: string;
  direction: string;
  bytes_transferred: number;
  total_bytes: number;
  status: string;
  saved_path?: string | null;
}

export interface HotspotStatus {
  active: boolean;
  ssid: string;
  password: string;
  message: string;
}

export interface RoomSnapshot {
  peer_id: string;
  username: string;
  hostname: string;
  local_ip: string;
  role: RoomRole;
  room_name?: string | null;
  room_pin?: string | null;
  host_ip?: string | null;
  data_blocker_active: boolean;
  policy: InternetPolicy;
  broadcast_relay_active: boolean;
  unblocked_exes: string[];
  peers: PeerInfo[];
  pending_requests: AccessRequest[];
  blocked_apps: BlockedAppEvent[];
  traffic: TrafficStats;
  hotspot: HotspotStatus;
}
