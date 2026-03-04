import { useRef, useEffect } from "react";

export interface KVPair { key: string; value: string; enabled: boolean; }

interface Props {
  pairs: KVPair[];
  onChange: (pairs: KVPair[]) => void;
  keyPlaceholder?: string;
  valuePlaceholder?: string;
  readOnly?: boolean;
}

export function KeyValueEditor({ pairs, onChange, keyPlaceholder = "Key", valuePlaceholder = "Value", readOnly = false }: Props) {
  const update = (i: number, field: keyof KVPair, val: string | boolean) => {
    onChange(pairs.map((p, j) => j === i ? { ...p, [field]: val } : p));
  };
  const remove = (i: number) => onChange(pairs.filter((_, j) => j !== i));
  const add = () => onChange([...pairs, { key: "", value: "", enabled: true }]);

  const lastRef = useRef<HTMLInputElement>(null);
  const prevLen = useRef(pairs.length);
  useEffect(() => {
    if (pairs.length > prevLen.current) lastRef.current?.focus();
    prevLen.current = pairs.length;
  }, [pairs.length]);

  return (
    <div>
      {/* Column headers */}
      <div style={{
        display: "flex", alignItems: "center", gap: "var(--sp-2)",
        padding: "0 var(--sp-2)", marginBottom: "var(--sp-2)",
      }}>
        <span style={{ width: 20 }} />
        <span className="label" style={{ flex: 1 }}>{keyPlaceholder}</span>
        <span className="label" style={{ flex: 1 }}>{valuePlaceholder}</span>
        <span style={{ width: 32 }} />
      </div>

      {/* Rows */}
      <div style={{ borderRadius: "var(--r-lg)", border: "1px solid var(--border-subtle)", overflow: "hidden" }}>
        {pairs.length === 0 && (
          <div style={{
            padding: "var(--sp-8) var(--sp-6)", textAlign: "center",
            color: "var(--text-muted)", fontSize: "var(--fs-sm)",
          }}>
            No {keyPlaceholder.toLowerCase()}s added yet
          </div>
        )}
        {pairs.map((p, i) => (
          <div
            key={i}
            style={{
              display: "flex", alignItems: "center", gap: "var(--sp-2)",
              padding: "var(--sp-1) var(--sp-3)",
              borderBottom: i < pairs.length - 1 ? "1px solid var(--border-subtle)" : "none",
              background: i % 2 === 0 ? "transparent" : "rgba(255,255,255,0.01)",
              opacity: p.enabled ? 1 : 0.3,
              transition: "all var(--dur) var(--ease)",
            }}
          >
            <input
              type="checkbox"
              checked={p.enabled}
              onChange={e => update(i, "enabled", e.target.checked)}
              disabled={readOnly}
              style={{ width: 15, height: 15, accentColor: "var(--blue)", cursor: "pointer", flexShrink: 0, borderRadius: "var(--r-xs)" }}
            />
            <input
              ref={i === pairs.length - 1 ? lastRef : undefined}
              type="text" value={p.key}
              onChange={e => update(i, "key", e.target.value)}
              placeholder={keyPlaceholder}
              readOnly={readOnly}
              className="font-mono"
              style={{
                flex: 1, background: "transparent", border: "none", outline: "none",
                color: "var(--cyan)", fontSize: "var(--fs-sm)",
                padding: "8px var(--sp-2)", borderRadius: "var(--r-sm)",
                transition: "background var(--dur)",
              }}
              onFocus={e => { e.currentTarget.style.background = "var(--bg-hover)"; }}
              onBlur={e => { e.currentTarget.style.background = "transparent"; }}
            />
            <input
              type="text" value={p.value}
              onChange={e => update(i, "value", e.target.value)}
              placeholder={valuePlaceholder}
              readOnly={readOnly}
              className="font-mono"
              style={{
                flex: 1, background: "transparent", border: "none", outline: "none",
                color: "var(--text-primary)", fontSize: "var(--fs-sm)",
                padding: "8px var(--sp-2)", borderRadius: "var(--r-sm)",
                transition: "background var(--dur)",
              }}
              onFocus={e => { e.currentTarget.style.background = "var(--bg-hover)"; }}
              onBlur={e => { e.currentTarget.style.background = "transparent"; }}
            />
            {!readOnly && (
              <button
                onClick={() => remove(i)}
                className="btn-ghost"
                style={{
                  opacity: 0, padding: "4px", color: "var(--red)",
                  transition: "opacity var(--dur)",
                  borderRadius: "var(--r-xs)",
                }}
                onMouseEnter={e => { e.currentTarget.style.opacity = "1"; }}
                onMouseLeave={e => { e.currentTarget.style.opacity = "0"; }}
              >
                <svg width={12} height={12} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5}><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
              </button>
            )}
          </div>
        ))}
      </div>

      {/* Add */}
      {!readOnly && (
        <button onClick={add} style={{
          display: "flex", alignItems: "center", gap: "var(--sp-2)",
          padding: "var(--sp-2) var(--sp-3)", marginTop: "var(--sp-3)",
          color: "var(--text-muted)", fontSize: "var(--fs-sm)", fontWeight: 500,
          borderRadius: "var(--r-sm)",
          transition: "all var(--dur)",
        }}
          onMouseEnter={e => { e.currentTarget.style.color = "var(--blue)"; e.currentTarget.style.background = "var(--bg-selected)"; }}
          onMouseLeave={e => { e.currentTarget.style.color = "var(--text-muted)"; e.currentTarget.style.background = "transparent"; }}
        >
          <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5}><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>
          Add {keyPlaceholder.toLowerCase()}
        </button>
      )}
    </div>
  );
}

export function headersToKV(h: Record<string, string> | undefined | null): KVPair[] {
  if (!h) return [];
  return Object.entries(h).map(([key, value]) => ({ key, value, enabled: true }));
}
export function kvToHeaders(pairs: KVPair[]): Record<string, string> {
  const r: Record<string, string> = {};
  for (const p of pairs) { if (p.enabled && p.key.trim()) r[p.key.trim()] = p.value; }
  return r;
}
