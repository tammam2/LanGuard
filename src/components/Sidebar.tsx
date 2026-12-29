import { Gamepad2, HardDriveUpload, Network, RefreshCw, Settings, Wrench } from "lucide-react";
import type { TabId } from "../utils/uiTypes";

interface SidebarProps {
  tab: TabId;
  onSelectTab: (tab: TabId) => void;
  peerCount: number;
  blockedAppCount: number;
  warningCount: number;
  transferCount: number;
  onFixLan: () => void;
  onEmergencyRestore: () => void;
}

export function Sidebar({
  tab,
  onSelectTab,
  peerCount,
  blockedAppCount,
  warningCount,
  transferCount,
  onFixLan,
  onEmergencyRestore,
}: SidebarProps) {
  const navItems = [
    { id: "lobby" as TabId, label: "Lobby & Peers", icon: Network, badge: peerCount },
    { id: "games" as TabId, label: "Smart Auth & Games", icon: Gamepad2, badge: blockedAppCount },
    { id: "fixer" as TabId, label: "LAN Fixer & Hotspot", icon: Wrench, badge: warningCount },
    { id: "files" as TabId, label: "File & Game Drop", icon: HardDriveUpload, badge: transferCount },
    { id: "settings" as TabId, label: "Settings", icon: Settings, badge: 0 },
  ];

  return (
    <aside className="w-56 bg-surface-900 border-r border-surface-700 p-3 flex flex-col gap-1.5">
      {navItems.map((item) => {
        const Icon = item.icon;
        const active = tab === item.id;
        return (
          <button
            key={item.id}
            onClick={() => onSelectTab(item.id)}
            className={`flex items-center justify-between px-3 py-2.5 rounded-lg text-xs font-medium transition ${
              active
                ? "bg-emerald-500/15 text-emerald-300 border border-emerald-500/30"
                : "text-slate-300 hover:bg-surface-800 border border-transparent"
            }`}
          >
            <span className="flex items-center gap-2.5">
              <Icon className="w-4 h-4" />
              {item.label}
            </span>
            {item.badge > 0 && (
              <span className="px-1.5 py-0.5 rounded-full text-[10px] font-bold bg-surface-700 text-slate-300">
                {item.badge}
              </span>
            )}
          </button>
        );
      })}

      <div className="mt-auto pt-3 border-t border-surface-700 space-y-2">
        <button
          onClick={onFixLan}
          className="w-full py-2 px-3 rounded-lg bg-emerald-600/20 hover:bg-emerald-600/35 border border-emerald-500/40 text-xs text-emerald-300 font-semibold flex items-center justify-center gap-1.5 transition"
        >
          <Wrench className="w-3.5 h-3.5" /> Quick Fix LAN &amp; Ping
        </button>
        <button
          onClick={onEmergencyRestore}
          className="w-full py-2 px-3 rounded-lg bg-surface-800 hover:bg-rose-950/60 border border-surface-600 hover:border-rose-500/40 text-xs text-slate-300 hover:text-rose-300 flex items-center justify-center gap-1.5 transition"
        >
          <RefreshCw className="w-3.5 h-3.5" /> Restore Internet
        </button>
      </div>
    </aside>
  );
}
