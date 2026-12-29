import { useCallback, useEffect, useRef, useState } from "react";
import type { ToastKind, ToastMessage } from "../utils/uiTypes";

export function useToast() {
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const timersRef = useRef<Set<number>>(new Set());

  useEffect(() => {
    const timers = timersRef.current;
    return () => {
      timers.forEach((id) => window.clearTimeout(id));
      timers.clear();
    };
  }, []);

  const notify = useCallback((text: string, kind: ToastKind = "info") => {
    setToast({ kind, text });
    const id = window.setTimeout(() => {
      timersRef.current.delete(id);
      setToast((prev) => (prev?.text === text ? null : prev));
    }, 4500);
    timersRef.current.add(id);
  }, []);

  return { toast, notify };
}
