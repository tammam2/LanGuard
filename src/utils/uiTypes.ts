import type { PeerInfo } from "../types";

export type TabId = "lobby" | "games" | "fixer" | "files" | "settings";

export type TransferFilter = "all" | "receive" | "send" | "text";

export type ToastKind = "info" | "warn" | "ok";

export interface ToastMessage {
  kind: ToastKind;
  text: string;
}

export interface PeerContextMenuState {
  x: number;
  y: number;
  peer: PeerInfo;
}

export type HotspotMode = "windows_hotspot" | "offline_direct";
export type HotspotBand = "auto" | "2.4ghz" | "5ghz";
