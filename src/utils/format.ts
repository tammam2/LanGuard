export function formatBytesPerSec(bps: number): string {
  if (bps < 1024) return `${bps} B/s`;
  if (bps < 1024 * 1024) return `${(bps / 1024).toFixed(1)} KB/s`;
  return `${(bps / (1024 * 1024)).toFixed(2)} MB/s`;
}

export function formatBytes(b: number): string {
  if (b < 1024) return `${b} B`;
  if (b < 1024 * 1024) return `${(b / 1024).toFixed(1)} KB`;
  if (b < 1024 * 1024 * 1024) return `${(b / (1024 * 1024)).toFixed(2)} MB`;
  return `${(b / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function formatEta(secs?: number | null): string {
  if (secs == null || secs <= 0) return "";
  if (secs < 60) return `${secs}s left`;
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  if (m < 60) return `${m}m ${s}s left`;
  const h = Math.floor(m / 60);
  return `${h}h ${m % 60}m left`;
}

export function isHttpUrl(text?: string | null): boolean {
  if (!text) return false;
  return /^https?:\/\/\S+$/i.test(text.trim());
}

export function pathLeaf(p: string): string {
  const parts = p.replace(/\\/g, "/").split("/").filter(Boolean);
  return parts[parts.length - 1] || p;
}

export type PeerDeviceBadge = "TV" | "Phone" | "PC";

export function getPeerDeviceBadge(peer: {
  hostname?: string;
  device_type?: string;
}): PeerDeviceBadge {
  const dt = peer.device_type?.trim().toLowerCase();
  if (dt === "tv") return "TV";
  if (dt === "phone" || peer.hostname?.toLowerCase() === "android") return "Phone";
  return "PC";
}

export function getPeerBadgeClasses(badge: PeerDeviceBadge): string {
  if (badge === "TV") {
    return "bg-amber-500/20 text-amber-300 border border-amber-400/40";
  }
  if (badge === "Phone") {
    return "bg-sky-500/15 text-sky-300 border border-sky-400/35";
  }
  return "bg-surface-800 text-slate-300 border border-surface-600";
}
