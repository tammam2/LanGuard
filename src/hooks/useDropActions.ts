import { useState } from "react";
import { api } from "../api";
import type { AppSnapshot, FileTransferProgress } from "../types";
import { pathLeaf } from "../utils/format";
import type { ToastKind, TransferFilter } from "../utils/uiTypes";

interface UseDropActionsParams {
  snap: AppSnapshot | null;
  dropPeerIp: string;
  dropPaths: string[];
  dropText: string;
  setDropPaths: (paths: string[]) => void;
  setDropText: (text: string) => void;
  setSendingDrop: (sending: boolean) => void;
  setSendingText: (sending: boolean) => void;
  setTransferFilter: (filter: TransferFilter) => void;
  setTransfers: (transfers: FileTransferProgress[]) => void;
  notify: (text: string, kind?: ToastKind) => void;
}

export function useDropActions(p: UseDropActionsParams) {
  const {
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
  } = p;

  const [downloadingTvApk, setDownloadingTvApk] = useState(false);
  const [sendingTvApk, setSendingTvApk] = useState(false);

  const handlePickDropFiles = async () => {
    try {
      const picked = await api.pickFiles("Choose File(s) to Send Over LAN");
      if (picked && picked.length > 0) {
        setDropPaths(picked);
      }
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handlePickDropFolder = async () => {
    try {
      const picked = await api.pickFolder("Choose Game or Mod Folder to Send Over LAN");
      if (picked) {
        setDropPaths([picked]);
      }
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleSendDrop = async () => {
    if (!dropPeerIp || dropPaths.length === 0) return;
    setSendingDrop(true);
    try {
      const peerName = snap?.peers.find((peer) => peer.ip === dropPeerIp)?.username || dropPeerIp;
      if (dropPaths.length === 1) {
        await api.sendFile(dropPeerIp, peerName, dropPaths[0]);
        notify(`Transfer started — waiting for ${peerName} to accept...`, "info");
      } else {
        await api.sendFiles(dropPeerIp, peerName, dropPaths);
        notify(`Batch transfer (${dropPaths.length} items) started — waiting for ${peerName}...`, "info");
      }
      setDropPaths([]);
      api.getTransfers().then(setTransfers);
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      setSendingDrop(false);
    }
  };

  const handleSendTextDrop = async () => {
    const trimmed = dropText.trim();
    if (!dropPeerIp || !trimmed) return;
    setSendingText(true);
    try {
      const peerName = snap?.peers.find((peer) => peer.ip === dropPeerIp)?.username || dropPeerIp;
      await api.sendText(dropPeerIp, peerName, trimmed);
      setDropText("");
      setTransferFilter("text");
      notify(`Sent text/link to ${peerName}`, "ok");
      api.getTransfers().then(setTransfers);
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      setSendingText(false);
    }
  };

  const handlePasteClipboard = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text) setDropText(text);
    } catch {
      notify("Clipboard is empty or inaccessible.", "warn");
    }
  };

  const handleCancelTransfer = async (transferId: string) => {
    try {
      await api.cancelTransfer(transferId);
      notify("Cancelling transfer...", "info");
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleClearHistory = async () => {
    try {
      const remaining = await api.clearTransferHistory();
      setTransfers(remaining);
      notify("Cleared finished transfer history.", "ok");
    } catch (e) {
      notify(String(e), "warn");
    }
  };

  const handleDownloadTvApk = async () => {
    setDownloadingTvApk(true);
    notify("Downloading latest LanGuard TV APK from GitHub...", "info");
    try {
      const savedPath = await api.downloadTvApkCache();
      notify(`TV APK cached (${pathLeaf(savedPath)}) — ready for LAN download & send!`, "ok");
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      setDownloadingTvApk(false);
    }
  };

  const handleSendTvApk = async (peerIp: string, peerName?: string) => {
    if (!peerIp) return;
    const resolvedName =
      peerName || snap?.peers.find((peer) => peer.ip === peerIp)?.username || peerIp;
    setSendingTvApk(true);
    notify(`Preparing TV APK for ${resolvedName}...`, "info");
    try {
      const sentPath = await api.sendTvApk(peerIp, resolvedName);
      notify(`Sending TV APK (${pathLeaf(sentPath)}) to ${resolvedName}...`, "ok");
      api.getTransfers().then(setTransfers);
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      setSendingTvApk(false);
    }
  };

  return {
    downloadingTvApk,
    sendingTvApk,
    handlePickDropFiles,
    handlePickDropFolder,
    handleSendDrop,
    handleSendTextDrop,
    handlePasteClipboard,
    handleCancelTransfer,
    handleClearHistory,
    handleDownloadTvApk,
    handleSendTvApk,
  };
}
