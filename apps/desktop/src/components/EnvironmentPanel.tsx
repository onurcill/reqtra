import { useState, useEffect, useCallback } from "react";
import * as api from "../lib/api";
import type { EnvironmentInfo, VariableInfo } from "../lib/types";
import { Check, X, AlertTriangle, Loader, Shield, Globe } from "./Icons";

interface Props {
  environmentName: string | null;
  allEnvironments: EnvironmentInfo[];
  onSaved?: () => void;
  onDeleted?: () => void;
}

interface EditableVar {
  key: string;
  value: string;
  secret: boolean;
  description: string;
  isNew?: boolean;
}

export function EnvironmentPanel({ environmentName, allEnvironments, onSaved, onDeleted }: Props) {
  const [env, setEnv] = useState<EnvironmentInfo | null>(null);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [inherits, setInherits] = useState<string | null>(null);
  const [variables, setVariables] = useState<EditableVar[]>([]);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [isNew, setIsNew] = useState(false);

  /* ─── Load environment data ─── */
  useEffect(() => {
    if (!environmentName) {
      // New environment mode
      setIsNew(true);
      setEnv(null);
      setName("");
      setDescription("");
      setInherits("_base");
      setVariables([{ key: "", value: "", secret: false, description: "", isNew: true }]);
      setDirty(true);
      setError(null);
      return;
    }

    const found = allEnvironments.find((e) => e.name === environmentName);
    if (!found) return;

    setIsNew(false);
    setEnv(found);
    setName(found.name);
    setDescription(found.description ?? "");
    setInherits(found.inherits ?? null);
    setVariables(
      found.variables.map((v) => ({
        key: v.key,
        value: v.isSecret ? "" : v.value, // Don't show masked value
        secret: v.isSecret,
        description: v.description ?? "",
      }))
    );
    setDirty(false);
    setError(null);
  }, [environmentName, allEnvironments]);

  /* ─── Variable management ─── */
  const updateVar = (index: number, field: keyof EditableVar, value: string | boolean) => {
    setVariables((prev) => prev.map((v, i) => (i === index ? { ...v, [field]: value } : v)));
    setDirty(true);
  };

  const removeVar = (index: number) => {
    setVariables((prev) => prev.filter((_, i) => i !== index));
    setDirty(true);
  };

  const addVar = () => {
    setVariables((prev) => [...prev, { key: "", value: "", secret: false, description: "", isNew: true }]);
    setDirty(true);
  };

  /* ─── Save ─── */
  const handleSave = async () => {
    if (!name.trim()) {
      setError("Environment name is required");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await api.saveEnvironment({
        id: env?.id,
        name: name.trim(),
        description: description.trim() || null,
        inherits: inherits || null,
        variables: variables
          .filter((v) => v.key.trim())
          .map((v) => ({
            key: v.key.trim(),
            value: v.value,
            secret: v.secret,
            description: v.description.trim() || null,
          })),
      });
      setDirty(false);
      setIsNew(false);
      onSaved?.();
    } catch (e: any) {
      setError(`Save failed: ${e.message ?? e}`);
    } finally {
      setSaving(false);
    }
  };

  /* ─── Delete ─── */
  const handleDelete = async () => {
    if (!env || isNew) return;
    if (env.name === "_base") {
      setError("Cannot delete _base environment");
      return;
    }
    if (!confirm(`Delete environment "${env.name}"? This cannot be undone.`)) return;
    try {
      await api.deleteEnvironment(env.name);
      onDeleted?.();
    } catch (e: any) {
      setError(`Delete failed: ${e.message ?? e}`);
    }
  };

  /* ─── Keyboard shortcuts ─── */
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "s") {
        e.preventDefault();
        if (dirty) handleSave();
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [dirty, name, description, inherits, variables, env]);

  /* ─── Empty state ─── */
  if (!environmentName && !isNew) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center gap-4" style={{ background: "var(--bg-base)" }}>
        <Globe />
        <div className="text-center">
          <p className="text-sm" style={{ color: "var(--text-secondary)" }}>Select an environment</p>
          <p className="text-xs mt-1" style={{ color: "var(--text-muted)" }}>Choose from the sidebar or create a new one</p>
        </div>
      </div>
    );
  }

  /* ─── Color for environment ─── */
  const envColor = name === "production" || name === "prod"
    ? "var(--red)"
    : name === "staging" || name === "stg"
    ? "var(--amber)"
    : name === "_base"
    ? "var(--text-muted)"
    : "var(--green)";

  const parentEnvNames = allEnvironments
    .filter((e) => e.name !== name)
    .map((e) => e.name);

  return (
    <div className="flex-1 flex flex-col overflow-hidden" style={{ background: "var(--bg-base)" }}>

      {/* ─── Header ─── */}
      <div className="shrink-0 px-5 pt-4 pb-3" style={{ borderBottom: "1px solid var(--border-subtle)" }}>
        <div className="flex items-center gap-3 mb-3">
          {/* Color badge */}
          <div
            className="w-3 h-3 rounded-full shrink-0"
            style={{ background: envColor }}
          />
          {/* Name */}
          <input
            type="text"
            value={name}
            onChange={(e) => { setName(e.target.value); setDirty(true); }}
            placeholder="environment-name"
            disabled={!isNew && name === "_base"}
            className="flex-1 text-lg font-bold bg-transparent outline-none"
            style={{ color: "var(--text-primary)" }}
          />

          {/* Actions */}
          <div className="flex items-center gap-2">
            {dirty && (
              <button
                onClick={handleSave}
                disabled={saving}
                className="flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-semibold transition-all animate-fade-in"
                style={{
                  background: "rgba(61,214,140,0.12)",
                  border: "1px solid rgba(61,214,140,0.3)",
                  color: "var(--green)",
                }}
                title="Save (Ctrl+S)"
              >
                {saving ? <Loader /> : <Check />}
                {saving ? "Saving..." : "Save"}
              </button>
            )}
            {!isNew && name !== "_base" && (
              <button
                onClick={handleDelete}
                className="flex items-center gap-1 px-2 py-1.5 rounded-md text-[11px] transition-colors"
                style={{ color: "var(--text-muted)" }}
                onMouseEnter={(e) => { e.currentTarget.style.color = "var(--red)"; }}
                onMouseLeave={(e) => { e.currentTarget.style.color = "var(--text-muted)"; }}
              >
                <X /> Delete
              </button>
            )}
          </div>
        </div>

        {/* Description + Inherits */}
        <div className="flex gap-4">
          <div className="flex-1">
            <input
              type="text"
              value={description}
              onChange={(e) => { setDescription(e.target.value); setDirty(true); }}
              placeholder="Description (optional)"
              className="w-full text-xs bg-transparent outline-none"
              style={{ color: "var(--text-secondary)" }}
            />
          </div>
          <div className="flex items-center gap-2 shrink-0">
            <span className="text-[10px] font-medium uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
              Inherits:
            </span>
            <select
              value={inherits ?? ""}
              onChange={(e) => { setInherits(e.target.value || null); setDirty(true); }}
              className="px-2 py-1 rounded text-[11px] font-mono outline-none cursor-pointer"
              style={{ background: "var(--bg-raised)", border: "1px solid var(--border-default)", color: "var(--cyan)" }}
            >
              <option value="">None</option>
              {parentEnvNames.map((n) => (
                <option key={n} value={n}>{n}</option>
              ))}
            </select>
          </div>
        </div>
      </div>

      {/* ─── Error ─── */}
      {error && (
        <div
          className="mx-5 mt-3 px-3 py-2.5 rounded-md text-xs flex items-center gap-2 animate-fade-in"
          style={{ background: "rgba(244,88,102,0.08)", border: "1px solid rgba(244,88,102,0.2)", color: "var(--red)" }}
        >
          <AlertTriangle /> {error}
        </div>
      )}

      {/* ─── Variables Table ─── */}
      <div className="flex-1 overflow-auto px-5 py-4">
        <div className="flex items-center justify-between mb-3">
          <span className="text-[10px] font-semibold uppercase tracking-wider" style={{ color: "var(--text-tertiary)" }}>
            Variables ({variables.filter((v) => v.key.trim()).length})
          </span>
          {env?.isEncrypted && (
            <span className="flex items-center gap-1 text-[10px]" style={{ color: "var(--amber)" }}>
              <Shield /> Encrypted
            </span>
          )}
        </div>

        {/* Column headers */}
        <div
          className="flex items-center gap-2 px-1 pb-2 text-[9px] font-semibold uppercase tracking-wider"
          style={{ color: "var(--text-muted)", borderBottom: "1px solid var(--border-subtle)" }}
        >
          <span style={{ width: 32 }}>Secret</span>
          <span className="flex-[2]">Key</span>
          <span className="flex-[3]">Value</span>
          <span className="flex-[2]">Description</span>
          <span style={{ width: 28 }} />
        </div>

        {/* Rows */}
        {variables.map((v, i) => (
          <div
            key={i}
            className="flex items-center gap-2 px-1 py-[5px] group"
            style={{ borderBottom: "1px solid var(--border-subtle)" }}
          >
            {/* Secret toggle */}
            <button
              onClick={() => updateVar(i, "secret", !v.secret)}
              className="w-8 h-6 flex items-center justify-center rounded shrink-0 transition-colors"
              style={{
                background: v.secret ? "rgba(244,88,102,0.1)" : "transparent",
                color: v.secret ? "var(--red)" : "var(--text-muted)",
              }}
              title={v.secret ? "Secret (encrypted)" : "Not secret"}
            >
              {v.secret ? <Shield /> : (
                <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" opacity="0.4">
                  <circle cx="12" cy="12" r="10"/>
                </svg>
              )}
            </button>

            {/* Key */}
            <input
              type="text"
              value={v.key}
              onChange={(e) => updateVar(i, "key", e.target.value)}
              placeholder="KEY_NAME"
              className="flex-[2] bg-transparent text-xs font-mono outline-none px-2 py-1.5 rounded"
              style={{ color: "var(--cyan)" }}
              onFocus={(e) => { e.currentTarget.style.background = "var(--bg-overlay)"; }}
              onBlur={(e) => { e.currentTarget.style.background = "transparent"; }}
            />

            {/* Value */}
            <input
              type={v.secret ? "password" : "text"}
              value={v.value}
              onChange={(e) => updateVar(i, "value", e.target.value)}
              placeholder={v.secret ? "••••••••" : "value"}
              className="flex-[3] bg-transparent text-xs font-mono outline-none px-2 py-1.5 rounded"
              style={{ color: v.secret ? "var(--red)" : "var(--text-primary)" }}
              onFocus={(e) => { e.currentTarget.style.background = "var(--bg-overlay)"; }}
              onBlur={(e) => { e.currentTarget.style.background = "transparent"; }}
            />

            {/* Description */}
            <input
              type="text"
              value={v.description}
              onChange={(e) => updateVar(i, "description", e.target.value)}
              placeholder="description"
              className="flex-[2] bg-transparent text-xs outline-none px-2 py-1.5 rounded"
              style={{ color: "var(--text-muted)" }}
              onFocus={(e) => { e.currentTarget.style.background = "var(--bg-overlay)"; }}
              onBlur={(e) => { e.currentTarget.style.background = "transparent"; }}
            />

            {/* Remove */}
            <button
              onClick={() => removeVar(i)}
              className="w-7 h-6 flex items-center justify-center rounded opacity-0 group-hover:opacity-50 hover:!opacity-100 transition-opacity shrink-0"
              style={{ color: "var(--red)" }}
            >
              <X />
            </button>
          </div>
        ))}

        {/* Add variable button */}
        <button
          onClick={addVar}
          className="flex items-center gap-1.5 px-2 py-3 text-[11px] font-medium transition-colors w-full"
          style={{ color: "var(--text-muted)" }}
          onMouseEnter={(e) => { e.currentTarget.style.color = "var(--blue)"; }}
          onMouseLeave={(e) => { e.currentTarget.style.color = "var(--text-muted)"; }}
        >
          <span className="text-sm leading-none">+</span> Add variable
        </button>

        {/* Info box for _base */}
        {name === "_base" && (
          <div
            className="mt-4 px-3 py-2.5 rounded-md text-xs"
            style={{ background: "rgba(77,155,255,0.06)", border: "1px solid rgba(77,155,255,0.15)", color: "var(--text-secondary)" }}
          >
            <strong style={{ color: "var(--blue)" }}>_base</strong> variables are inherited by all environments.
            Other environments can override these values.
          </div>
        )}

        {/* Inheritance info */}
        {inherits && (
          <div
            className="mt-4 px-3 py-2.5 rounded-md text-xs"
            style={{ background: "var(--bg-surface)", border: "1px solid var(--border-subtle)", color: "var(--text-secondary)" }}
          >
            Inherits from <span className="font-mono font-medium" style={{ color: "var(--cyan)" }}>{inherits}</span>
            {(() => {
              const parent = allEnvironments.find((e) => e.name === inherits);
              if (!parent) return null;
              return (
                <span style={{ color: "var(--text-muted)" }}>
                  {" "}— {parent.variables.length} variables will be inherited
                </span>
              );
            })()}
          </div>
        )}
      </div>
    </div>
  );
}
