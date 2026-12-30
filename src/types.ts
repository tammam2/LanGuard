export type InternetPolicy =
  | { mode: "block_all" }
  | { mode: "full_internet" }
  | { mode: "timed_peek"; until_unix: number }
  | {
      mode: "app_whitelist";
      apps: string[];
      until_unix?: number | null;
    };

export interface AppSettings {
  device_name: string;
  receive_folder?: string | null;
  receive_policy: "always_ask" | "auto_trusted" | "auto_all" | string;
  duplicate_policy: "auto_rename" | "overwrite" | string;
  auto_sort_subfolders: boolean;
  max_transfer_mbps?: number | null;
  compression_mode?: string;
  allow_legacy_plaintext?: boolean;
  allow_browser_uploads?: boolean;
  trusted_peer_certs?: Record<string, string>;
}

export interface CertInfo {
  fingerprint: string;
  pairing_code: string;
}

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
  ping_ms?: number | null;
  jitter_ms?: number | null;
  packet_loss_pct: number;
  data_blocked: boolean;
  device_type?: string;
  tls_port?: number | null;
  cert_fingerprint?: string | null;
  active_games: ActiveGameServer[];
  last_seen_unix: number;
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
  description: string;
  interface_index: number;
  ip: string;
  subnet_prefix: number;
  gateway?: string | null;
  ssid?: string | null;
  network_category: string;
  interface_metric: number;
  is_wifi: boolean;
  is_virtual: boolean;
}

export interface LanHealthReport {
  adapter?: NetworkAdapterInfo | null;
  virtual_adapters_detected: string[];
  is_private_network: boolean;
  metric_optimized: boolean;
  ap_isolation_suspected: boolean;
  warnings: string[];
  summary: string;
}

export interface TrafficStats {
  lan_bytes_per_sec: number;
  internet_bytes_per_sec: number;
  rx_bytes_per_sec: number;
  tx_bytes_per_sec: number;
  active_transfer_bps: number;
  monitored_adapter?: string | null;
  total_lan_bytes: number;
  total_blocked_attempts: number;
  data_blocker_active: boolean;
  failsafe_armed: boolean;
  locked_ssid?: string | null;
}

export interface FileTransferProgress {
  transfer_id: string;
  batch_id?: string | null;
  batch_total?: number | null;
  filename: string;
  is_folder: boolean;
  is_text: boolean;
  text_content?: string | null;
  files_transferred: number;
  total_files: number;
  peer_name: string;
  peer_ip: string;
  direction: string;
  bytes_transferred: number;
  total_bytes: number;
  speed_bps: number;
  eta_secs?: number | null;
  status: string;
  saved_path?: string | null;
  paused?: boolean;
  peer_paused?: boolean;
  can_retry?: boolean;
  sha256_verified?: boolean | null;
}

export interface PendingIncomingTransfer {
  transfer_id: string;
  batch_id?: string | null;
  batch_total?: number | null;
  filename: string;
  is_folder: boolean;
  total_bytes: number;
  file_count: number;
  sender_name: string;
  sender_ip: string;
}

export interface HotspotStatus {
  active: boolean;
  ssid: string;
  password: string;
  mode: string;
  band: string;
  message: string;
}

export interface SelfShareStatus {
  active: boolean;
  url: string;
  port: number;
  filename: string;
}

export interface UpdateInfo {
  version: string;
  download_url: string;
  asset_name: string;
  release_notes: string;
  html_url: string;
}

export interface UpdateState {
  checking: boolean;
  downloading: boolean;
  progress_pct: number;
  available?: UpdateInfo | null;
  status_msg?: string | null;
  error?: string | null;
}

export interface AppSnapshot {
  peer_id: string;
  username: string;
  hostname: string;
  local_ip: string;
  selected_adapter_index?: number | null;
  adapters: NetworkAdapterInfo[];
  data_blocker_active: boolean;
  policy: InternetPolicy;
  broadcast_relay_active: boolean;
  unblocked_exes: string[];
  peers: PeerInfo[];
  blocked_apps: BlockedAppEvent[];
  traffic: TrafficStats;
  hotspot: HotspotStatus;
  self_share: SelfShareStatus;
  pending_incoming: PendingIncomingTransfer[];
  settings: AppSettings;
  effective_drops_folder: string;
  browser_upload_pin?: string | null;
  update?: UpdateState;
}
