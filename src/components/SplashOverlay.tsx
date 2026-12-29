import { useEffect, useRef, useState } from "react";

export function SplashOverlay({ onDone }: { onDone: () => void }) {
  const [exiting, setExiting] = useState(false);
  const onDoneRef = useRef(onDone);
  onDoneRef.current = onDone;

  useEffect(() => {
    const t1 = window.setTimeout(() => setExiting(true), 1700);
    const t2 = window.setTimeout(() => onDoneRef.current(), 2150);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
    };
  }, []);

  return (
    <div
      className={`fixed inset-0 z-[100] bg-surface-950 flex flex-col items-center justify-center select-none pointer-events-auto transition-all duration-500 ease-out ${
        exiting ? "opacity-0 scale-[1.03]" : "opacity-100 scale-100"
      }`}
    >
      <div
        className="absolute w-72 h-72 rounded-full pointer-events-none"
        style={{
          background:
            "radial-gradient(circle, rgba(16,185,129,0.16) 0%, rgba(16,185,129,0.04) 45%, rgba(9,12,18,0) 72%)",
        }}
      />
      <div className="relative flex flex-col items-center">
        <div className="lg-splash-icon w-20 h-20 rounded-2xl bg-surface-900/90 border border-emerald-500/35 shadow-[0_0_32px_rgba(16,185,129,0.2)] flex items-center justify-center p-2.5">
          <img
            src="/app-icon.png"
            alt="LanGuard"
            className="w-full h-full object-contain rounded-xl"
            draggable={false}
          />
        </div>
        <div className="lg-splash-title mt-4 text-2xl font-bold tracking-tight text-white">
          LanGuard
        </div>
        <div className="lg-splash-credit mt-1 text-xs font-medium tracking-wide text-slate-400">
          by Tammam Jahjah
        </div>
      </div>
    </div>
  );
}
