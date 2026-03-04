import { useState, useEffect, useCallback, useRef } from "react";
import * as api from "../lib/api";
import type { GrpcRequest } from "../lib/types";
import { Check, X, AlertTriangle, Loader, Clock, Zap, Copy, Shield, ChevronDown } from "./Icons";
import { KeyValueEditor, headersToKV, kvToHeaders, type KVPair } from "./KeyValueEditor";

/* ═══════════════════════════════════════════════════════════════
 * Props
 * ═══════════════════════════════════════════════════════════════ */

interface Props {
  request: GrpcRequest | null;
  requestPath: string | null;
  activeEnvironment: string | null;
  onSaved?: () => void;
  onDeleted?: () => void;
}

/* ═══════════════════════════════════════════════════════════════
 * Constants
 * ═══════════════════════════════════════════════════════════════ */

const CALL_TYPE_LABELS: Record<string, { label: string; color: string; icon: string }> = {
  unary:            { label: "UNARY",     color: "var(--green)",  icon: "→" },
  server_streaming: { label: "SERVER →",  color: "var(--blue)",   icon: "⇉" },
  client_streaming: { label: "→ CLIENT",  color: "var(--amber)",  icon: "⇇" },
  bidi_streaming:   { label: "BIDI ↔",   color: "var(--purple)", icon: "⇄" },
};

const GRPC_STATUS_COLORS: Record<string, string> = {
  OK: "var(--green)",
  CANCELLED: "var(--amber)",
  UNKNOWN: "var(--red)",
  INVALID_ARGUMENT: "var(--amber)",
  DEADLINE_EXCEEDED: "var(--red)",
  NOT_FOUND: "var(--amber)",
  ALREADY_EXISTS: "var(--amber)",
  PERMISSION_DENIED: "var(--red)",
  RESOURCE_EXHAUSTED: "var(--red)",
  FAILED_PRECONDITION: "var(--amber)",
  ABORTED: "var(--red)",
  OUT_OF_RANGE: "var(--amber)",
  UNIMPLEMENTED: "var(--red)",
  INTERNAL: "var(--red)",
  UNAVAILABLE: "var(--red)",
  DATA_LOSS: "var(--red)",
  UNAUTHENTICATED: "var(--red)",
};

/* ═══════════════════════════════════════════════════════════════
 * Component
 * ═══════════════════════════════════════════════════════════════ */

export function GrpcPanel({ request, requestPath, activeEnvironment, onSaved, onDeleted }: Props) {
  // ─── Draft state ───
  const [draft, setDraft] = useState<GrpcRequest | null>(null);
  const [metadataPairs, setMetadataPairs] = useState<KVPair[]>([]);
  const [payloadText, setPayloadText] = useState("{}");
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // ─── Proto introspection state ───
  const [protoFiles, setProtoFiles] = useState<api.ProtoFileEntry[]>([]);
  const [introspection, setIntrospection] = useState<api.IntrospectionResult | null>(null);
  const [introspecting, setIntrospecting] = useState(false);
  const [protoError, setProtoError] = useState<string | null>(null);

  // ─── Execution state ───
  const [executing, setExecuting] = useState(false);
  const [response, setResponse] = useState<api.GrpcExecutionResponse | null>(null);
  const [copied, setCopied] = useState(false);

  // ─── UI state ───
  const [reqTab, setReqTab] = useState<"payload" | "metadata" | "config">("payload");
  const [resTab, setResTab] = useState<"response" | "metadata" | "info">("response");
  const payloadRef = useRef<HTMLTextAreaElement>(null);

  /* ─── Load proto file list on mount ─── */
  useEffect(() => {
    api.listProtoFiles().then(setProtoFiles).catch(() => setProtoFiles([]));
  }, []);

  /* ─── Sync from loaded request ─── */
  useEffect(() => {
    if (!request) { setDraft(null); return; }
    const safe: GrpcRequest = {
      ...request,
      metadata: request.metadata ?? {},
      tags: request.tags ?? [],
      assertions: request.assertions ?? [],
      payload: request.payload ?? {},
      deadline_ms: request.deadline_ms ?? 10000,
      tls: request.tls ?? { enabled: true, skip_verify: false },
    };
    setDraft(safe);
    setMetadataPairs(headersToKV(safe.metadata));
    setPayloadText(JSON.stringify(safe.payload, null, 2));
    setResponse(null);
    setError(null);
    setProtoError(null);
    setDirty(false);

    // Auto-introspect if proto_file is set
    if (safe.proto_file) {
      doIntrospect(safe.proto_file);
    }
  }, [request]);

  /* ─── Proto introspection ─── */
  const doIntrospect = useCallback(async (protoPath: string) => {
    if (!protoPath.trim()) return;
    setIntrospecting(true);
    setProtoError(null);
    try {
      const result = await api.introspectProto(protoPath);
      setIntrospection(result);
    } catch (e: any) {
      const msg = typeof e === "string" ? e : e?.message ?? JSON.stringify(e);
      setProtoError(msg);
      setIntrospection(null);
    } finally {
      setIntrospecting(false);
    }
  }, []);

  /* ─── Derived data from introspection ─── */
  const services = introspection?.services ?? [];
  const selectedService = services.find((s) => s.fullName === draft?.service);
  const methods = selectedService?.methods ?? [];
  const selectedMethod = methods.find((m) => m.name === draft?.method);

  /* ─── Handlers ─── */
  const updateDraft = (patch: Partial<GrpcRequest>) => {
    setDraft((prev) => prev ? { ...prev, ...patch } : prev);
    setDirty(true);
  };

  const handleProtoFileChange = (protoPath: string) => {
    updateDraft({ proto_file: protoPath });
    if (protoPath) doIntrospect(protoPath);
    else { setIntrospection(null); setProtoError(null); }
  };

  const handleServiceChange = (fullName: string) => {
    updateDraft({ service: fullName, method: "" });
    // Auto-select first method
    const svc = services.find((s) => s.fullName === fullName);
    if (svc?.methods.length === 1) {
      handleMethodChange(svc.methods[0].name, svc.methods);
    }
  };

  const handleMethodChange = (methodName: string, methodsList?: api.ProtoMethod[]) => {
    const list = methodsList ?? methods;
    const method = list.find((m) => m.name === methodName);
    if (method) {
      const skeleton = JSON.stringify(method.inputSkeleton, null, 2);
      // Only auto-fill payload if current payload is empty or default
      const currentTrimmed = payloadText.trim();
      const shouldAutoFill = !currentTrimmed || currentTrimmed === "{}" || currentTrimmed === "{\n}";
      if (shouldAutoFill) {
        setPayloadText(skeleton);
      }
      updateDraft({
        method: methodName,
        call_type: method.callType as GrpcRequest["call_type"],
      });
    } else {
      updateDraft({ method: methodName });
    }
  };

  /* ─── Save ─── */
  const handleSave = async () => {
    if (!draft || !requestPath) return;
    setSaving(true);
    setError(null);
    try {
      let parsedPayload: unknown;
      try { parsedPayload = JSON.parse(payloadText); }
      catch { parsedPayload = {}; }

      const toSave: GrpcRequest = {
        format_version: draft.format_version ?? 1,
        id: draft.id,
        name: draft.name,
        description: draft.description || null,
        service: draft.service,
        method: draft.method,
        proto_file: draft.proto_file,
        target: draft.target,
        call_type: draft.call_type,
        payload: parsedPayload,
        metadata: kvToHeaders(metadataPairs),
        deadline_ms: draft.deadline_ms ?? 10000,
        tls: draft.tls ?? { enabled: true, skip_verify: false },
        assertions: [],
        tags: draft.tags ?? [],
      };

      const normalized = requestPath.replace(/\\/g, "/");
      const parts = normalized.split("/");
      const reqIdx = parts.indexOf("requests");
      let folder = "";
      if (reqIdx >= 0 && parts.length > reqIdx + 2) {
        folder = parts.slice(reqIdx + 1, -1).join("/");
      }

      await api.saveGrpcRequest(folder, toSave);
      setDirty(false);
      onSaved?.();
    } catch (e: any) {
      setError(`Save failed: ${e?.message ?? e}`);
    } finally {
      setSaving(false);
    }
  };

  /* ─── Execute ─── */
  const handleExecute = async () => {
    if (!requestPath) return;
    if (dirty) await handleSave();
    setExecuting(true);
    setError(null);
    try {
      const result = await api.executeGrpcRequest(requestPath, activeEnvironment ?? undefined);
      setResponse(result);
      setResTab("response");
    } catch (e: any) {
      const msg = typeof e === "string" ? e : e?.message ?? JSON.stringify(e);
      setError(msg);
    } finally {
      setExecuting(false);
    }
  };

  /* ─── Delete ─── */
  const handleDelete = async () => {
    if (!requestPath) return;
    if (!confirm(`Delete "${draft?.name}"?`)) return;
    try {
      await api.deleteRequest(requestPath);
      onDeleted?.();
    } catch (e: any) {
      setError(`Delete failed: ${e?.message ?? e}`);
    }
  };

  /* ─── Copy response ─── */
  const handleCopy = () => {
    if (response?.responseJson) {
      navigator.clipboard.writeText(response.responseJson);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    }
  };

  /* ─── Keyboard shortcuts ─── */
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "s") { e.preventDefault(); if (dirty) handleSave(); }
      if ((e.ctrlKey || e.metaKey) && e.key === "Enter") { e.preventDefault(); handleExecute(); }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  });

  /* ─── Empty state ─── */
  if (!draft) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center gap-3" style={{ background: "var(--bg-base)", color: "var(--text-muted)" }}>
        <svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" opacity="0.4">
          <path d="M13 2L3 14h9l-1 8 10-12h-9l1-8z" />
        </svg>
        <p className="text-sm">Select a gRPC request to edit</p>
        <p className="text-xs" style={{ color: "var(--text-muted)", opacity: 0.6 }}>
          Place .proto files in <span className="font-mono">schemas/proto/</span> for auto-discovery
        </p>
      </div>
    );
  }

  const callInfo = CALL_TYPE_LABELS[draft.call_type] ?? CALL_TYPE_LABELS.unary;

  return (
    <div className="flex-1 flex flex-col overflow-hidden" style={{ background: "var(--bg-base)" }}>

      {/* ═══ Row 1: Target + Execute ═══ */}
      <div className="shrink-0 flex items-center gap-2 px-4 py-2.5" style={{ borderBottom: "1px solid var(--border-subtle)" }}>
        {/* Call type badge */}
        <span
          className="px-2 py-1 rounded text-[10px] font-bold font-mono tracking-wider shrink-0"
          style={{ background: `${callInfo.color}15`, border: `1px solid ${callInfo.color}40`, color: callInfo.color }}
        >
          {callInfo.icon} {callInfo.label}
        </span>

        {/* Target input */}
        <input
          type="text"
          value={draft.target}
          onChange={(e) => updateDraft({ target: e.target.value })}
          placeholder="localhost:50051 or {{grpc_host}}:{{grpc_port}}"
          className="flex-1 px-3 py-1.5 rounded text-sm font-mono outline-none"
          style={{ background: "var(--bg-surface)", border: "1px solid var(--border-default)", color: "var(--text-primary)" }}
        />

        {/* Execute button */}
        <button
          onClick={handleExecute}
          disabled={executing || !draft.service || !draft.method}
          className="flex items-center gap-1.5 px-4 py-1.5 rounded-md text-xs font-semibold transition-all shrink-0"
          style={{
            background: executing ? "var(--bg-raised)" : "rgba(187,128,255,0.12)",
            border: `1px solid ${executing ? "var(--border-default)" : "rgba(187,128,255,0.3)"}`,
            color: executing ? "var(--text-muted)" : "var(--purple)",
            opacity: (!draft.service || !draft.method) ? 0.5 : 1,
          }}
          title="Invoke (Ctrl+Enter)"
        >
          {executing ? <Loader /> : <Zap />}
          {executing ? "Invoking..." : "Invoke"}
        </button>
      </div>

      {/* ═══ Row 2: Proto → Service → Method (cascading pickers) ═══ */}
      <div
        className="shrink-0 flex items-center gap-3 px-4 py-2"
        style={{ borderBottom: "1px solid var(--border-subtle)", background: "var(--bg-surface)" }}
      >
        {/* Request name */}
        <input
          type="text"
          value={draft.name}
          onChange={(e) => updateDraft({ name: e.target.value })}
          className="text-sm font-semibold bg-transparent outline-none shrink-0"
          style={{ color: "var(--text-primary)", width: 140 }}
          placeholder="Request name"
        />

        <Divider />

        {/* Proto file picker */}
        <FieldGroup label="Proto">
          {protoFiles.length > 0 ? (
            <select
              value={draft.proto_file}
              onChange={(e) => handleProtoFileChange(e.target.value)}
              className="bg-transparent outline-none text-xs font-mono cursor-pointer"
              style={{ color: draft.proto_file ? "var(--text-secondary)" : "var(--text-muted)", maxWidth: 180 }}
            >
              <option value="">Select .proto file...</option>
              {protoFiles.map((f) => (
                <option key={f.path} value={f.path}>{f.name}</option>
              ))}
            </select>
          ) : (
            <input
              type="text"
              value={draft.proto_file}
              onChange={(e) => handleProtoFileChange(e.target.value)}
              placeholder="schemas/proto/service.proto"
              className="bg-transparent outline-none text-xs font-mono"
              style={{ color: "var(--text-secondary)", width: 180 }}
            />
          )}
          {introspecting && <Loader />}
        </FieldGroup>

        <Divider />

        {/* Service picker */}
        <FieldGroup label="Service">
          {services.length > 0 ? (
            <select
              value={draft.service}
              onChange={(e) => handleServiceChange(e.target.value)}
              className="bg-transparent outline-none text-xs font-mono cursor-pointer font-medium"
              style={{ color: draft.service ? "var(--cyan)" : "var(--text-muted)", maxWidth: 200 }}
            >
              <option value="">Select service...</option>
              {services.map((s) => (
                <option key={s.fullName} value={s.fullName}>{s.name}</option>
              ))}
            </select>
          ) : (
            <input
              type="text"
              value={draft.service}
              onChange={(e) => updateDraft({ service: e.target.value })}
              placeholder="package.ServiceName"
              className="bg-transparent outline-none text-xs font-mono"
              style={{ color: "var(--cyan)", width: 160 }}
            />
          )}
        </FieldGroup>

        <Divider />

        {/* Method picker */}
        <FieldGroup label="Method">
          {methods.length > 0 ? (
            <select
              value={draft.method}
              onChange={(e) => handleMethodChange(e.target.value)}
              className="bg-transparent outline-none text-xs font-mono cursor-pointer font-bold"
              style={{ color: draft.method ? "var(--green)" : "var(--text-muted)", maxWidth: 160 }}
            >
              <option value="">Select method...</option>
              {methods.map((m) => (
                <option key={m.name} value={m.name}>
                  {m.name} ({CALL_TYPE_LABELS[m.callType]?.icon ?? "→"})
                </option>
              ))}
            </select>
          ) : (
            <input
              type="text"
              value={draft.method}
              onChange={(e) => updateDraft({ method: e.target.value })}
              placeholder="MethodName"
              className="bg-transparent outline-none text-xs font-mono font-bold"
              style={{ color: "var(--green)", width: 120 }}
            />
          )}
        </FieldGroup>

        <div className="flex-1" />

        {/* Save / Delete */}
        {dirty && (
          <button
            onClick={handleSave}
            disabled={saving}
            className="flex items-center gap-1 px-2.5 py-1 rounded text-[11px] font-semibold animate-fade-in"
            style={{ background: "rgba(61,214,140,0.1)", border: "1px solid rgba(61,214,140,0.3)", color: "var(--green)" }}
            title="Save (Ctrl+S)"
          >
            {saving ? <Loader /> : <Check />}
            {saving ? "Saving..." : "Save"}
          </button>
        )}
        <button
          onClick={handleDelete}
          className="px-1.5 py-1 rounded text-[11px] transition-colors"
          style={{ color: "var(--text-muted)" }}
          onMouseEnter={(e) => { e.currentTarget.style.color = "var(--red)"; }}
          onMouseLeave={(e) => { e.currentTarget.style.color = "var(--text-muted)"; }}
          title="Delete request"
        >
          <X />
        </button>
      </div>

      {/* ═══ Proto error / info banner ═══ */}
      {protoError && (
        <div
          className="shrink-0 mx-4 mt-2 px-3 py-2 rounded text-xs flex items-start gap-2 animate-fade-in"
          style={{ background: "rgba(244,88,102,0.08)", border: "1px solid rgba(244,88,102,0.2)", color: "var(--red)" }}
        >
          <AlertTriangle />
          <div>
            <strong>Proto compilation failed:</strong>
            <pre className="mt-1 whitespace-pre-wrap font-mono text-[10px] opacity-80">{protoError}</pre>
          </div>
        </div>
      )}

      {introspection && !protoError && services.length > 0 && !draft.service && (
        <div
          className="shrink-0 mx-4 mt-2 px-3 py-2 rounded text-xs flex items-center gap-2"
          style={{ background: "rgba(77,155,255,0.06)", border: "1px solid rgba(77,155,255,0.15)", color: "var(--blue)" }}
        >
          <Zap />
          Found {services.length} service{services.length > 1 ? "s" : ""} with{" "}
          {services.reduce((n, s) => n + s.methods.length, 0)} methods — select a service above
        </div>
      )}

      {/* ═══ Error banner ═══ */}
      {error && (
        <div
          className="shrink-0 mx-4 mt-2 px-3 py-2 rounded text-xs flex items-start gap-2 animate-fade-in"
          style={{ background: "rgba(244,88,102,0.08)", border: "1px solid rgba(244,88,102,0.2)", color: "var(--red)" }}
        >
          <AlertTriangle />
          <pre className="whitespace-pre-wrap font-mono text-[10px]">{error}</pre>
        </div>
      )}

      {/* ═══ Split: Request Editor / Response Viewer ═══ */}
      <div className="flex-1 flex overflow-hidden">

        {/* ─── Left: Request Editor ─── */}
        <div className="flex-1 flex flex-col overflow-hidden" style={{ borderRight: "1px solid var(--border-subtle)" }}>
          {/* Tabs */}
          <div className="shrink-0 flex gap-0 px-2 pt-1" style={{ borderBottom: "1px solid var(--border-subtle)" }}>
            {(["payload", "metadata", "config"] as const).map((tab) => (
              <button
                key={tab}
                onClick={() => setReqTab(tab)}
                className="px-3 py-1.5 text-[11px] font-medium capitalize transition-colors"
                style={{
                  color: reqTab === tab ? "var(--text-primary)" : "var(--text-muted)",
                  borderBottom: reqTab === tab ? "2px solid var(--purple)" : "2px solid transparent",
                }}
              >
                {tab}
                {tab === "metadata" && metadataPairs.filter((p) => p.key.trim()).length > 0 && (
                  <span className="ml-1 px-1 rounded text-[9px]" style={{ background: "var(--bg-raised)", color: "var(--text-muted)" }}>
                    {metadataPairs.filter((p) => p.key.trim()).length}
                  </span>
                )}
              </button>
            ))}

            {/* Method info chip */}
            {selectedMethod && (
              <div className="ml-auto flex items-center gap-2 pr-2 text-[10px]" style={{ color: "var(--text-muted)" }}>
                <span className="font-mono">{selectedMethod.inputType.split(".").pop()}</span>
                <span>→</span>
                <span className="font-mono">{selectedMethod.outputType.split(".").pop()}</span>
              </div>
            )}
          </div>

          {/* Tab content */}
          <div className="flex-1 overflow-auto">
            {reqTab === "payload" && (
              <div className="relative h-full">
                {/* Line numbers gutter */}
                <textarea
                  ref={payloadRef}
                  value={payloadText}
                  onChange={(e) => { setPayloadText(e.target.value); setDirty(true); }}
                  placeholder='{\n  "field": "value"\n}'
                  spellCheck={false}
                  className="w-full h-full resize-none outline-none text-xs font-mono leading-relaxed p-3"
                  style={{ background: "transparent", color: "var(--text-primary)", tabSize: 2 }}
                />
                {/* Auto-fill hint */}
                {selectedMethod && payloadText.trim() === "{}" && (
                  <button
                    onClick={() => {
                      setPayloadText(JSON.stringify(selectedMethod.inputSkeleton, null, 2));
                      setDirty(true);
                    }}
                    className="absolute bottom-3 right-3 px-2.5 py-1 rounded text-[10px] font-medium transition-colors"
                    style={{
                      background: "rgba(187,128,255,0.1)",
                      border: "1px solid rgba(187,128,255,0.3)",
                      color: "var(--purple)",
                    }}
                  >
                    Fill skeleton for {selectedMethod.inputType.split(".").pop()}
                  </button>
                )}
              </div>
            )}

            {reqTab === "metadata" && (
              <div className="p-3">
                <KeyValueEditor
                  pairs={metadataPairs}
                  onChange={(pairs) => { setMetadataPairs(pairs); setDirty(true); }}
                  keyPlaceholder="metadata-key"
                  valuePlaceholder="value"
                />
              </div>
            )}

            {reqTab === "config" && (
              <div className="p-4 space-y-5">
                {/* Deadline */}
                <ConfigField label="Deadline (ms)">
                  <input
                    type="number"
                    value={draft.deadline_ms ?? 10000}
                    onChange={(e) => updateDraft({ deadline_ms: parseInt(e.target.value) || 10000 })}
                    className="px-2 py-1.5 rounded text-xs font-mono outline-none w-28"
                    style={{ background: "var(--bg-surface)", border: "1px solid var(--border-default)", color: "var(--text-primary)" }}
                  />
                </ConfigField>

                {/* TLS */}
                <ConfigField label="TLS">
                  <div className="space-y-2">
                    <label className="flex items-center gap-2 text-xs cursor-pointer" style={{ color: "var(--text-secondary)" }}>
                      <input
                        type="checkbox"
                        checked={draft.tls?.enabled ?? true}
                        onChange={(e) => updateDraft({ tls: { ...(draft.tls ?? { enabled: true, skip_verify: false }), enabled: e.target.checked } })}
                        style={{ color: "var(--purple)" }}
                      />
                      TLS enabled
                    </label>
                    <label className="flex items-center gap-2 text-xs cursor-pointer" style={{ color: "var(--text-secondary)" }}>
                      <input
                        type="checkbox"
                        checked={draft.tls?.skip_verify ?? false}
                        onChange={(e) => updateDraft({ tls: { ...(draft.tls ?? { enabled: true, skip_verify: false }), skip_verify: e.target.checked } })}
                        style={{ color: "var(--purple)" }}
                      />
                      Skip certificate verification
                    </label>
                  </div>
                </ConfigField>

                {/* Call type override */}
                <ConfigField label="Call Type">
                  <select
                    value={draft.call_type}
                    onChange={(e) => updateDraft({ call_type: e.target.value as GrpcRequest["call_type"] })}
                    className="px-2 py-1.5 rounded text-xs font-mono outline-none cursor-pointer"
                    style={{ background: "var(--bg-surface)", border: "1px solid var(--border-default)", color: callInfo.color }}
                  >
                    <option value="unary">Unary</option>
                    <option value="server_streaming">Server Streaming</option>
                    <option value="client_streaming">Client Streaming</option>
                    <option value="bidi_streaming">Bidirectional Streaming</option>
                  </select>
                </ConfigField>

                {/* Description */}
                <ConfigField label="Description">
                  <textarea
                    value={draft.description ?? ""}
                    onChange={(e) => updateDraft({ description: e.target.value || null })}
                    placeholder="What does this RPC do?"
                    rows={3}
                    className="w-full px-2 py-1.5 rounded text-xs outline-none resize-none"
                    style={{ background: "var(--bg-surface)", border: "1px solid var(--border-default)", color: "var(--text-secondary)" }}
                  />
                </ConfigField>

                {/* Proto info (read-only) */}
                {introspection && (
                  <ConfigField label="Proto Info">
                    <div className="text-[10px] font-mono space-y-1" style={{ color: "var(--text-muted)" }}>
                      <div>Package: <span style={{ color: "var(--cyan)" }}>{introspection.package || "(root)"}</span></div>
                      <div>Services: {introspection.services.length}</div>
                      <div>Messages: {introspection.messageTypes.length}</div>
                    </div>
                  </ConfigField>
                )}
              </div>
            )}
          </div>
        </div>

        {/* ─── Right: Response Viewer ─── */}
        <div className="flex-1 flex flex-col overflow-hidden" style={{ minWidth: 0 }}>
          {!response ? (
            <div className="flex-1 flex flex-col items-center justify-center gap-3" style={{ color: "var(--text-muted)" }}>
              <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" opacity="0.3">
                <path d="M13 2L3 14h9l-1 8 10-12h-9l1-8z" />
              </svg>
              <div className="text-center">
                <p className="text-xs">Hit Invoke to send</p>
                <p className="text-[10px] mt-1 opacity-60">Ctrl+Enter</p>
              </div>
            </div>
          ) : (
            <>
              {/* Response status bar */}
              <div className="shrink-0 flex items-center gap-3 px-3 py-2" style={{ borderBottom: "1px solid var(--border-subtle)" }}>
                <span
                  className="px-2 py-0.5 rounded text-[11px] font-bold font-mono"
                  style={{
                    background: `${GRPC_STATUS_COLORS[response.status] ?? "var(--text-muted)"}15`,
                    color: GRPC_STATUS_COLORS[response.status] ?? "var(--text-muted)",
                  }}
                >
                  {response.status}
                </span>
                <span className="flex items-center gap-1 text-[10px] font-mono" style={{ color: "var(--text-muted)" }}>
                  <Clock /> {response.elapsedMs}ms
                </span>
                {response.bodySizeBytes > 0 && (
                  <span className="text-[10px] font-mono" style={{ color: "var(--text-muted)" }}>
                    {formatBytes(response.bodySizeBytes)}
                  </span>
                )}
                <div className="flex-1" />
                {response.responseJson && (
                  <button
                    onClick={handleCopy}
                    className="flex items-center gap-1 px-2 py-0.5 rounded text-[10px] transition-colors"
                    style={{ color: copied ? "var(--green)" : "var(--text-muted)" }}
                  >
                    {copied ? <Check /> : <Copy />}
                    {copied ? "Copied" : "Copy"}
                  </button>
                )}
              </div>

              {/* Response tabs */}
              <div className="shrink-0 flex gap-0 px-2" style={{ borderBottom: "1px solid var(--border-subtle)" }}>
                {(["response", "metadata", "info"] as const).map((tab) => (
                  <button
                    key={tab}
                    onClick={() => setResTab(tab)}
                    className="px-3 py-1.5 text-[11px] font-medium capitalize transition-colors"
                    style={{
                      color: resTab === tab ? "var(--text-primary)" : "var(--text-muted)",
                      borderBottom: resTab === tab ? "2px solid var(--purple)" : "2px solid transparent",
                    }}
                  >
                    {tab}
                    {tab === "metadata" && Object.keys(response.responseMetadata ?? {}).length > 0 && (
                      <span className="ml-1 px-1 rounded text-[9px]" style={{ background: "var(--bg-raised)", color: "var(--text-muted)" }}>
                        {Object.keys(response.responseMetadata).length}
                      </span>
                    )}
                  </button>
                ))}
              </div>

              {/* Response content */}
              <div className="flex-1 overflow-auto">
                {resTab === "response" && (
                  <div className="p-3">
                    {response.responseJson ? (
                      <pre className="text-xs font-mono whitespace-pre-wrap leading-relaxed" style={{ color: "var(--text-primary)" }}>
                        {formatJson(response.responseJson)}
                      </pre>
                    ) : (
                      <div className="text-center py-8">
                        <p className="text-xs" style={{ color: "var(--text-secondary)" }}>{response.statusMessage}</p>
                      </div>
                    )}
                  </div>
                )}

                {resTab === "metadata" && (
                  <div className="p-3 space-y-0">
                    {Object.entries(response.responseMetadata ?? {}).length > 0 ? (
                      Object.entries(response.responseMetadata).map(([k, v]) => (
                        <div key={k} className="flex text-xs font-mono py-1.5" style={{ borderBottom: "1px solid var(--border-subtle)" }}>
                          <span className="w-2/5 shrink-0 truncate pr-2" style={{ color: "var(--cyan)" }}>{k}</span>
                          <span className="truncate" style={{ color: "var(--text-primary)" }}>{v}</span>
                        </div>
                      ))
                    ) : (
                      <p className="text-xs text-center py-8" style={{ color: "var(--text-muted)" }}>No response metadata</p>
                    )}
                  </div>
                )}

                {resTab === "info" && (
                  <div className="p-4 space-y-4 text-xs">
                    <InfoRow label="Target" value={response.resolvedTarget} color="var(--green)" mono />
                    <InfoRow label="Service" value={response.resolvedService} color="var(--cyan)" mono />
                    <InfoRow label="Method" value={response.resolvedMethod} color="var(--green)" mono />
                    <InfoRow label="Elapsed" value={`${response.elapsedMs}ms`} />
                    <InfoRow label="Body size" value={formatBytes(response.bodySizeBytes)} />
                    <InfoRow label="Receipt" value={response.receiptHash} mono />

                    <div>
                      <span className="font-semibold block mb-1.5" style={{ color: "var(--text-muted)" }}>Payload sent:</span>
                      <pre
                        className="text-[11px] font-mono p-2.5 rounded whitespace-pre-wrap leading-relaxed"
                        style={{ background: "var(--bg-surface)", border: "1px solid var(--border-subtle)", color: "var(--text-primary)" }}
                      >
                        {formatJson(response.payloadSent)}
                      </pre>
                    </div>
                  </div>
                )}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}

/* ═══════════════════════════════════════════════════════════════
 * Sub-components
 * ═══════════════════════════════════════════════════════════════ */

function Divider() {
  return <span className="text-[10px] select-none" style={{ color: "var(--border-default)" }}>│</span>;
}

function FieldGroup({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center gap-1.5">
      <span className="text-[9px] font-semibold uppercase tracking-wider shrink-0" style={{ color: "var(--text-muted)" }}>
        {label}:
      </span>
      {children}
    </div>
  );
}

function ConfigField({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div>
      <label className="text-[10px] font-semibold uppercase tracking-wider block mb-1.5" style={{ color: "var(--text-muted)" }}>
        {label}
      </label>
      {children}
    </div>
  );
}

function InfoRow({ label, value, color, mono }: { label: string; value: string; color?: string; mono?: boolean }) {
  return (
    <div className="flex items-baseline gap-2">
      <span className="text-[10px] font-semibold uppercase tracking-wider shrink-0 w-20" style={{ color: "var(--text-muted)" }}>
        {label}
      </span>
      <span className={`text-xs truncate ${mono ? "font-mono" : ""}`} style={{ color: color ?? "var(--text-primary)" }}>
        {value}
      </span>
    </div>
  );
}

/* ═══════════════════════════════════════════════════════════════
 * Helpers
 * ═══════════════════════════════════════════════════════════════ */

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatJson(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}
