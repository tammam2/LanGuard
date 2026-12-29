import type { FileTransferProgress } from "../types";
import type { TransferFilter } from "./uiTypes";

export interface DisplayBatchEntry {
  kind: "batch";
  batchKey: string;
  batchId: string;
  direction: string;
  peerName: string;
  peerIp: string;
  items: FileTransferProgress[];
  totalExpected: number;
}

export type DisplayTransferEntry =
  | { kind: "single"; item: FileTransferProgress }
  | DisplayBatchEntry;

export function isReceiveDirection(direction: string): boolean {
  return direction === "receive" || direction === "receiving";
}

export function isSendDirection(direction: string): boolean {
  return direction === "send" || direction === "sending";
}

export function isWaitingStatus(status: string): boolean {
  return status === "waiting_approval" || status.startsWith("waiting");
}

export function isTransferringStatus(status: string): boolean {
  return status === "transferring" || status === "sending" || status === "receiving";
}

export function isActiveTransferStatus(status: string): boolean {
  return (
    isTransferringStatus(status) ||
    status === "paused" ||
    status === "connecting" ||
    isWaitingStatus(status)
  );
}

export function isErrorTransferStatus(status: string): boolean {
  return (
    status === "rejected" ||
    status === "incomplete" ||
    status === "failed" ||
    status.startsWith("failed")
  );
}

export function calcItemPercent(item: FileTransferProgress): number {
  if (item.total_bytes > 0) {
    return Math.min(100, Math.round((item.bytes_transferred / item.total_bytes) * 100));
  }
  return item.status === "completed" ? 100 : 0;
}

export function groupTransfersForDisplay(list: FileTransferProgress[]): DisplayTransferEntry[] {
  const result: DisplayTransferEntry[] = [];
  const batchMap = new Map<string, DisplayBatchEntry>();

  for (const item of list) {
    if (item.batch_id && !item.is_text) {
      const key = `${item.direction}:${item.batch_id}`;
      const existing = batchMap.get(key);
      if (existing) {
        existing.items.push(item);
      } else {
        const entry: DisplayBatchEntry = {
          kind: "batch",
          batchKey: key,
          batchId: item.batch_id,
          direction: item.direction,
          peerName: item.peer_name,
          peerIp: item.peer_ip,
          items: [item],
          totalExpected: item.batch_total ?? 1,
        };
        batchMap.set(key, entry);
        result.push(entry);
      }
    } else {
      result.push({ kind: "single", item });
    }
  }

  return result.map((entry) => {
    if (entry.kind === "batch" && entry.items.length === 1 && entry.totalExpected <= 1) {
      return { kind: "single", item: entry.items[0] };
    }
    return entry;
  });
}

export function partitionTransfers(
  transfers: FileTransferProgress[],
  filter: TransferFilter
) {
  const fileTransfers = transfers.filter((t) => !t.is_text);
  const textTransfers = transfers.filter((t) => t.is_text);
  const receivedFiles = fileTransfers.filter((t) => isReceiveDirection(t.direction));
  const sentFiles = fileTransfers.filter((t) => isSendDirection(t.direction));

  const filteredList =
    filter === "text"
      ? textTransfers
      : filter === "receive"
      ? receivedFiles
      : filter === "send"
      ? sentFiles
      : fileTransfers;

  return {
    fileTransfers,
    textTransfers,
    receivedFiles,
    sentFiles,
    displayEntries: groupTransfersForDisplay(filteredList),
  };
}
