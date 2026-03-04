import { useEffect, useState } from "react";
import * as api from "../lib/api";
import type { GitStatus } from "../lib/types";
import { GitBranch } from "./Icons";

interface BranchTransition {
  from: string | null;
  to: string | null;
  active: boolean;
}

interface Props {
  transition?: BranchTransition | null;
}

export function BranchIndicator({ transition }: Props) {
  const [status, setStatus] = useState<GitStatus | null>(null);

  useEffect(() => {
    const refresh = async () => { try { setStatus(await api.gitStatus()); } catch { setStatus(null); } };
    refresh();
    const id = setInterval(refresh, 10000);
    return () => clearInterval(id);
  }, []);

  useEffect(() => {
    if (transition && !transition.active) return;
    if (transition) {
      const id = setTimeout(async () => { try { setStatus(await api.gitStatus()); } catch {} }, 400);
      return () => clearTimeout(id);
    }
  }, [transition]);

  if (!status || !status.isGitRepo) {
    return (
      <div style={{
        display: "flex", alignItems: "center", gap: "6px",
        padding: "var(--sp-1) var(--sp-3)",
        borderRadius: "var(--r-md)",
        fontSize: "var(--fs-xs)", color: "var(--text-muted)",
      }}>
        <GitBranch />
        <span>No Git</span>
      </div>
    );
  }

  const isTransitioning = transition?.active;

  return (
    <div style={{
      display: "flex", alignItems: "center", gap: "6px",
      padding: "var(--sp-1) var(--sp-3)",
      borderRadius: "var(--r-md)",
      fontSize: "var(--fs-xs)",
      background: isTransitioning ? "rgba(167,139,250,0.12)" : "var(--bg-raised)",
      border: `1px solid ${isTransitioning ? "rgba(167,139,250,0.3)" : "var(--border-default)"}`,
      color: "var(--text-secondary)",
      boxShadow: isTransitioning ? "var(--shadow-glow-purple)" : "none",
      transition: "all var(--dur-normal) var(--ease)",
    }}>
      <span style={{
        color: "var(--purple)",
        display: "flex",
        animation: isTransitioning ? "spin 0.6s linear infinite" : "none",
      }}>
        <GitBranch />
      </span>
      <span className="font-mono" style={{
        fontWeight: 500,
        color: isTransitioning ? "var(--purple)" : "var(--text-primary)",
        transition: "color var(--dur)",
      }}>
        {transition?.active ? transition.to : (status.currentBranch ?? "HEAD")}
      </span>

      {status.headCommit && !isTransitioning && (
        <span className="font-mono" style={{ color: "var(--text-muted)", fontSize: "var(--fs-2xs)" }}>
          {status.headCommit}
        </span>
      )}

      {isTransitioning && (
        <span className="anim-fade-in" style={{
          fontSize: "9px", fontWeight: 600, textTransform: "uppercase",
          letterSpacing: "0.06em",
          padding: "2px 6px", borderRadius: "var(--r-xs)",
          background: "rgba(167,139,250,0.15)", color: "var(--purple)",
        }}>
          SWITCHED
        </span>
      )}

      {status.hasUncommittedChanges && !isTransitioning && (
        <span className="anim-pulse-dot" style={{
          width: 6, height: 6, borderRadius: "var(--r-full)",
          background: "var(--amber)", boxShadow: "0 0 4px rgba(251,191,36,0.4)",
        }} title="Uncommitted changes" />
      )}
    </div>
  );
}
