import { useState, useEffect, useCallback, createContext, useContext, useRef } from "react";

type ToastType = "success" | "error" | "info";
interface Toast { id: string; type: ToastType; message: string; detail?: string; duration: number; exiting?: boolean; }
interface ToastCtx { toast: (t: ToastType, m: string, d?: string, dur?: number) => void; success: (m: string, d?: string) => void; error: (m: string, d?: string) => void; info: (m: string, d?: string) => void; }

const Ctx = createContext<ToastCtx | null>(null);
export function useToast(): ToastCtx { const c = useContext(Ctx); if (!c) throw new Error("wrap in ToastProvider"); return c; }

export function ToastProvider({ children }: { children: React.ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const counter = useRef(0);

  const add = useCallback((type: ToastType, message: string, detail?: string, duration = 3500) => {
    const id = `t${++counter.current}`;
    setToasts(p => [...p.slice(-3), { id, type, message, detail, duration }]);
  }, []);

  const remove = useCallback((id: string) => {
    setToasts(p => p.map(t => t.id === id ? { ...t, exiting: true } : t));
    setTimeout(() => setToasts(p => p.filter(t => t.id !== id)), 200);
  }, []);

  const ctx: ToastCtx = {
    toast: add,
    success: (m, d) => add("success", m, d),
    error: (m, d) => add("error", m, d, 6000),
    info: (m, d) => add("info", m, d),
  };

  return (
    <Ctx.Provider value={ctx}>
      {children}
      <div className="toast-container">
        {toasts.map(t => <ToastItem key={t.id} toast={t} onDismiss={() => remove(t.id)} />)}
      </div>
    </Ctx.Provider>
  );
}

function ToastItem({ toast: t, onDismiss }: { toast: Toast; onDismiss: () => void }) {
  useEffect(() => { const id = setTimeout(onDismiss, t.duration); return () => clearTimeout(id); }, [t.duration, onDismiss]);

  const cfg = {
    success: { color: "var(--green)", icon: "M20 6L9 17l-5-5" },
    error:   { color: "var(--red)",   icon: "M10.29 3.86L1.82 18a2 2 0 001.71 3h16.94a2 2 0 001.71-3L13.71 3.86a2 2 0 00-3.42 0zM12 9v4m0 4h.01" },
    info:    { color: "var(--blue)",  icon: "M12 2a10 10 0 100 20 10 10 0 000-20zm0 14v-4m0-4h.01" },
  }[t.type];

  return (
    <div
      className={t.exiting ? "anim-toast-out" : "anim-toast-in"}
      style={{
        background: "var(--bg-raised)",
        border: "1px solid var(--border-default)",
        borderLeft: `3px solid ${cfg.color}`,
        borderRadius: "var(--r-md)",
        padding: "var(--sp-3) var(--sp-4)",
        display: "flex", alignItems: "flex-start", gap: "var(--sp-3)",
        maxWidth: 340, minWidth: 240,
        boxShadow: "var(--shadow-lg)",
        backdropFilter: "blur(12px)",
        WebkitBackdropFilter: "blur(12px)",
      }}
    >
      <svg width={15} height={15} viewBox="0 0 24 24" fill="none" stroke={cfg.color}
        strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" style={{ flexShrink: 0, marginTop: 1 }}>
        <path d={cfg.icon}/>
      </svg>
      <div style={{ flex: 1, minWidth: 0 }}>
        <p style={{ fontSize: "var(--fs-sm)", fontWeight: 500, color: "var(--text-primary)", margin: 0, lineHeight: "var(--lh-normal)" }}>{t.message}</p>
        {t.detail && <p style={{ fontSize: "var(--fs-xs)", color: "var(--text-secondary)", margin: "3px 0 0", lineHeight: "var(--lh-normal)" }}>{t.detail}</p>}
      </div>
      <button onClick={onDismiss} style={{
        color: "var(--text-muted)", flexShrink: 0, padding: "2px",
        borderRadius: "var(--r-xs)", marginTop: 0,
        transition: "all var(--dur)",
      }}
        onMouseEnter={e => { e.currentTarget.style.color = "var(--text-secondary)"; e.currentTarget.style.background = "var(--bg-hover)"; }}
        onMouseLeave={e => { e.currentTarget.style.color = "var(--text-muted)"; e.currentTarget.style.background = "transparent"; }}
      >
        <svg width={12} height={12} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={3}><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
      </button>
    </div>
  );
}
