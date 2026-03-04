import { useEffect, useState, useRef } from "react";
import * as api from "../lib/api";
import type { EnvironmentInfo } from "../lib/types";
import { ChevronDown, Shield } from "./Icons";

interface Props {
  onEnvironmentChange?: (env: string | null) => void;
}

export function EnvironmentSelector({ onEnvironmentChange }: Props) {
  const [envs, setEnvs] = useState<EnvironmentInfo[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    (async () => {
      try {
        const [environments, current] = await Promise.all([api.listEnvironments(), api.getActiveEnvironment()]);
        setEnvs(environments);
        setActive(current);
      } catch {}
    })();
  }, []);

  useEffect(() => {
    if (!open) return;
    const h = (e: MouseEvent) => { if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("mousedown", h);
    return () => document.removeEventListener("mousedown", h);
  }, [open]);

  const handleSelect = async (name: string | null) => {
    await api.setActiveEnvironment(name);
    setActive(name);
    setOpen(false);
    onEnvironmentChange?.(name);
  };

  const accent = getEnvAccent(active);

  return (
    <div ref={ref} style={{ position: "relative" }}>
      <button
        onClick={() => setOpen(!open)}
        style={{
          display: "flex", alignItems: "center", gap: "var(--sp-2)",
          padding: "6px var(--sp-3)",
          borderRadius: "var(--r-md)",
          fontSize: "var(--fs-xs)", fontWeight: 600,
          background: accent.bg,
          border: `1px solid ${accent.border}`,
          color: accent.text,
          transition: "all var(--dur)",
        }}
      >
        <span style={{
          width: 7, height: 7, borderRadius: "var(--r-full)", flexShrink: 0,
          background: accent.dot,
          boxShadow: `0 0 4px ${accent.dot}40`,
        }} />
        {active ?? "No Env"}
        <ChevronDown size={10} />
      </button>

      {open && (
        <div className="anim-slide-dn glass dropdown" style={{
          position: "absolute", top: "calc(100% + 8px)", right: 0,
          width: 240, padding: "var(--sp-2)", zIndex: 50,
        }}>
          <DropdownItem
            label="No Environment"
            sublabel="Base variables only"
            isActive={active === null}
            accent={getEnvAccent(null)}
            onClick={() => handleSelect(null)}
          />

          <div style={{ height: 1, background: "var(--border-subtle)", margin: "var(--sp-1) 0" }} />

          {envs.filter(e => e.name !== "_base").map((env) => (
            <DropdownItem
              key={env.id}
              label={env.name}
              sublabel={`${env.variables.length} vars${env.inherits ? ` · inherits ${env.inherits}` : ""}`}
              isActive={env.name === active}
              isEncrypted={env.isEncrypted}
              accent={getEnvAccent(env.name)}
              onClick={() => handleSelect(env.name)}
            />
          ))}
        </div>
      )}
    </div>
  );
}

function DropdownItem({ label, sublabel, isActive, isEncrypted, accent, onClick }: {
  label: string; sublabel?: string; isActive: boolean; isEncrypted?: boolean;
  accent: EnvAccent; onClick: () => void;
}) {
  return (
    <button
      onClick={onClick}
      style={{
        width: "100%", display: "flex", alignItems: "center", gap: "var(--sp-3)",
        padding: "var(--sp-2) var(--sp-3)", textAlign: "left",
        background: isActive ? "var(--bg-active)" : "transparent",
        borderRadius: "var(--r-sm)",
        transition: "all var(--dur)",
      }}
      onMouseEnter={(e) => { if (!isActive) e.currentTarget.style.background = "var(--bg-hover)"; }}
      onMouseLeave={(e) => { e.currentTarget.style.background = isActive ? "var(--bg-active)" : "transparent"; }}
    >
      <span style={{
        width: 8, height: 8, borderRadius: "var(--r-full)", flexShrink: 0,
        background: accent.dot,
      }} />
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{ fontSize: "var(--fs-sm)", fontWeight: 500, color: "var(--text-primary)", display: "flex", alignItems: "center", gap: "var(--sp-2)" }}>
          {label}
          {isEncrypted && <span style={{ color: "var(--amber)" }}><Shield /></span>}
        </div>
        {sublabel && (
          <div style={{ fontSize: "var(--fs-2xs)", marginTop: 2, color: "var(--text-muted)" }}>{sublabel}</div>
        )}
      </div>
      {isActive && (
        <span style={{ fontSize: "var(--fs-2xs)", fontFamily: "var(--font-mono)", color: accent.dot }}>●</span>
      )}
    </button>
  );
}

interface EnvAccent { bg: string; border: string; text: string; dot: string; }

function getEnvAccent(name: string | null): EnvAccent {
  if (!name) return { bg: "var(--bg-raised)", border: "var(--border-default)", text: "var(--text-secondary)", dot: "var(--text-muted)" };
  const n = name.toLowerCase();
  if (n.includes("prod")) return { bg: "rgba(248,113,113,0.08)", border: "rgba(248,113,113,0.2)", text: "#f87171", dot: "#f87171" };
  if (n.includes("staging") || n.includes("stag")) return { bg: "rgba(251,191,36,0.08)", border: "rgba(251,191,36,0.2)", text: "#fbbf24", dot: "#fbbf24" };
  if (n.includes("dev") || n.includes("local")) return { bg: "rgba(52,211,153,0.08)", border: "rgba(52,211,153,0.2)", text: "#34d399", dot: "#34d399" };
  return { bg: "rgba(91,160,255,0.08)", border: "rgba(91,160,255,0.2)", text: "#5b9fff", dot: "#5b9fff" };
}
