import { useState, useEffect, useCallback, useRef } from "react";
import * as api from "../lib/api";
import type { Request, RequestBody, Assertion, ExecutionResponse, AssertionResult } from "../lib/types";
import { Send, Loader, Check, X, AlertTriangle, Copy, Clock } from "./Icons";
import { KeyValueEditor, headersToKV, kvToHeaders, type KVPair } from "./KeyValueEditor";

const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"] as const;

const MC: Record<string, string> = {
  GET: "var(--m-get)", POST: "var(--m-post)", PUT: "var(--m-put)",
  PATCH: "var(--m-patch)", DELETE: "var(--m-delete)", HEAD: "var(--m-head)",
  OPTIONS: "var(--m-options)",
};

interface Props {
  request: Request | null;
  requestPath: string | null;
  activeEnvironment: string | null;
  onSaved?: () => void;
  onDeleted?: () => void;
}

type ReqTab = "headers" | "body" | "assertions" | "scripts";
type ResTab = "body" | "headers" | "assertions" | "receipt";

export function RequestPanel({ request, requestPath, activeEnvironment, onSaved, onDeleted }: Props) {
  const [draft, setDraft] = useState<Request | null>(null);
  const [headerPairs, setHeaderPairs] = useState<KVPair[]>([]);
  const [bodyText, setBodyText] = useState("");
  const [bodyType, setBodyType] = useState<"none" | "json" | "text" | "form_urlencoded">("none");
  const [formPairs, setFormPairs] = useState<KVPair[]>([]);
  const [response, setResponse] = useState<ExecutionResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reqTab, setReqTab] = useState<ReqTab>("headers");
  const [resTab, setResTab] = useState<ResTab>("body");
  const [copied, setCopied] = useState(false);
  const [methodOpen, setMethodOpen] = useState(false);
  const [dirty, setDirty] = useState(false);
  const methodRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!request) { setDraft(null); return; }
    const s: Request = { ...request, headers: request.headers ?? {}, tags: request.tags ?? [], assertions: request.assertions ?? [], body: request.body ?? { type: "none" }, description: request.description ?? null, pre_request_script: request.pre_request_script ?? null, post_response_script: request.post_response_script ?? null, timeout_ms: request.timeout_ms ?? 30000 };
    setDraft(s); setHeaderPairs(headersToKV(s.headers)); setResponse(null); setError(null); setDirty(false);
    const b = s.body;
    if (!b || b.type === "none") { setBodyType("none"); setBodyText(""); setFormPairs([]); }
    else if (b.type === "json") { setBodyType("json"); setBodyText(JSON.stringify(b.content, null, 2)); setFormPairs([]); }
    else if (b.type === "text") { setBodyType("text"); setBodyText(b.content as string); setFormPairs([]); }
    else if (b.type === "form_urlencoded") { setBodyType("form_urlencoded"); setBodyText(""); setFormPairs(Object.entries(b.content as Record<string, string>).map(([key, value]) => ({ key, value, enabled: true }))); }
  }, [request]);

  useEffect(() => {
    if (!methodOpen) return;
    const h = (e: MouseEvent) => { if (methodRef.current && !methodRef.current.contains(e.target as Node)) setMethodOpen(false); };
    document.addEventListener("mousedown", h);
    return () => document.removeEventListener("mousedown", h);
  }, [methodOpen]);

  const updateDraft = useCallback((patch: Partial<Request>) => {
    setDraft(prev => prev ? { ...prev, ...patch } : prev);
    setDirty(true);
  }, []);
  const handleMethodChange = (method: string) => { updateDraft({ method: method as Request["method"] }); setMethodOpen(false); };
  const handleHeadersChange = (pairs: KVPair[]) => { setHeaderPairs(pairs); updateDraft({ headers: kvToHeaders(pairs) }); };

  const buildBody = (): RequestBody => {
    if (bodyType === "json") { try { return { type: "json", content: JSON.parse(bodyText) }; } catch { return { type: "json", content: bodyText }; } }
    if (bodyType === "text") return { type: "text", content: bodyText };
    if (bodyType === "form_urlencoded") { const c: Record<string, string> = {}; for (const p of formPairs) { if (p.enabled && p.key.trim()) c[p.key.trim()] = p.value; } return { type: "form_urlencoded", content: c }; }
    return { type: "none" };
  };

  const handleSave = async () => {
    if (!draft || !requestPath) return;
    setSaving(true); setError(null);
    try {
      const toSave: Request = { format_version: draft.format_version ?? 1, id: draft.id, name: draft.name, method: draft.method, url: draft.url, description: draft.description || null, headers: kvToHeaders(headerPairs), body: buildBody(), assertions: (draft.assertions ?? []).filter(a => a.description?.trim()), pre_request_script: draft.pre_request_script || null, post_response_script: draft.post_response_script || null, tags: draft.tags ?? [], timeout_ms: draft.timeout_ms ?? 30000 };
      const normalized = requestPath.replace(/\\/g, "/");
      const parts = normalized.split("/");
      const reqIdx = parts.indexOf("requests");
      let folder = "";
      if (reqIdx >= 0 && parts.length > reqIdx + 2) folder = parts.slice(reqIdx + 1, -1).join("/");
      await api.saveRequest(folder, toSave);
      setDirty(false);
      onSaved?.();
    } catch (e: any) { setError(`Save failed: ${e.message ?? e}`); }
    finally { setSaving(false); }
  };

  const handleExecute = async () => {
    if (!draft || !requestPath) return;
    if (dirty) await handleSave();
    setLoading(true); setError(null); setResponse(null); setResTab("body");
    try {
      const r = await api.executeRequest(requestPath, activeEnvironment);
      setResponse(r);
    } catch (e: any) { setError(e.message ?? String(e)); }
    finally { setLoading(false); }
  };

  const handleDelete = async () => {
    if (!requestPath || !draft) return;
    if (!confirm(`Delete "${draft.name}"?`)) return;
    try { await api.deleteRequest(requestPath); onDeleted?.(); }
    catch (e: any) { setError(`Delete failed: ${e.message ?? e}`); }
  };

  const handleCopyBody = () => {
    if (!response?.body) return;
    navigator.clipboard.writeText(response.body);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (e.key === "s" && (e.metaKey || e.ctrlKey)) { e.preventDefault(); handleSave(); }
      if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) { e.preventDefault(); handleExecute(); }
    };
    document.addEventListener("keydown", h);
    return () => document.removeEventListener("keydown", h);
  }, [draft, requestPath, dirty, headerPairs, bodyType, bodyText, formPairs, activeEnvironment]);

  /* ─── Empty ─── */
  if (!draft || !requestPath) {
    return (
      <div style={{ flex: 1, display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", gap: "var(--sp-6)", background: "var(--bg-base)" }}>
        <div style={{ width: 72, height: 72, borderRadius: "var(--r-2xl)", background: "var(--bg-surface)", border: "1px solid var(--border-subtle)", display: "flex", alignItems: "center", justifyContent: "center" }}>
          <svg width={28} height={28} viewBox="0 0 24 24" fill="none" stroke="var(--text-muted)" strokeWidth={1.2} strokeLinecap="round" strokeLinejoin="round">
            <line x1="22" y1="2" x2="11" y2="13"/><polygon points="22 2 15 22 11 13 2 9 22 2"/>
          </svg>
        </div>
        <div style={{ textAlign: "center" }}>
          <p style={{ fontSize: "var(--fs-lg)", fontWeight: 500, color: "var(--text-secondary)", marginBottom: "var(--sp-1)" }}>Select a request</p>
          <p style={{ fontSize: "var(--fs-sm)", color: "var(--text-muted)", lineHeight: "var(--lh-relaxed)" }}>
            Choose from the sidebar or press <span className="kbd">⌘N</span> to create new
          </p>
        </div>
      </div>
    );
  }

  const mc = MC[draft.method] ?? "var(--blue)";

  return (
    <div style={{ flex: 1, display: "flex", flexDirection: "column", overflow: "hidden", background: "var(--bg-base)" }}>

      {/* ═══ HERO: Name + URL Bar ═══ */}
      <div style={{ flexShrink: 0, padding: "var(--sp-5) var(--sp-6)", borderBottom: "1px solid var(--border-subtle)" }}>
        {/* Name row */}
        <div style={{ display: "flex", alignItems: "center", gap: "var(--sp-2)", marginBottom: "var(--sp-3)" }}>
          <input type="text" value={draft.name} onChange={e => updateDraft({ name: e.target.value })} placeholder="Request name…"
            style={{
              flex: 1, background: "transparent", border: "none", outline: "none",
              color: "var(--text-primary)", fontSize: "var(--fs-xl)", fontWeight: 600, letterSpacing: "-0.015em",
            }}
          />
          {dirty && <span className="dot-unsaved" title="Unsaved changes" />}
          {(draft.tags ?? []).map((t, i) => (
            <span key={i} style={{
              fontSize: "var(--fs-2xs)", fontFamily: "var(--font-mono)",
              padding: "3px 8px", borderRadius: "var(--r-full)",
              background: "var(--bg-raised)", border: "1px solid var(--border-subtle)",
              color: "var(--text-muted)",
            }}>{t}</span>
          ))}
        </div>

        {/* URL bar */}
        <div className="url-bar" style={{ display: "flex", alignItems: "center", gap: 0, padding: "var(--sp-1)" }}>
          <div ref={methodRef} style={{ position: "relative", flexShrink: 0 }}>
            <button onClick={() => setMethodOpen(!methodOpen)} style={{
              display: "flex", alignItems: "center", gap: "6px",
              padding: "10px var(--sp-4)",
              borderRadius: "var(--r-md)", fontSize: "var(--fs-sm)", fontWeight: 700, fontFamily: "var(--font-mono)",
              color: mc, background: `color-mix(in srgb, ${mc} 8%, transparent)`, transition: "all var(--dur)",
            }}>
              {draft.method}
              <svg width={9} height={9} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={3}
                style={{ opacity: 0.5, transform: methodOpen ? "rotate(180deg)" : "none", transition: "transform var(--dur-normal)" }}>
                <path d="M6 9l6 6 6-6"/>
              </svg>
            </button>
            {methodOpen && (
              <div className="anim-slide-dn glass dropdown" style={{
                position: "absolute", top: "calc(100% + 6px)", left: 0, zIndex: 60,
                minWidth: 140, padding: "var(--sp-1)",
              }}>
                {METHODS.map(m => {
                  const c = MC[m]; const a = m === draft.method;
                  return (
                    <button key={m} onClick={() => handleMethodChange(m)} style={{
                      width: "100%", display: "flex", alignItems: "center", gap: "var(--sp-2)",
                      padding: "8px var(--sp-3)",
                      borderRadius: "var(--r-sm)", fontSize: "var(--fs-sm)", fontWeight: 700, fontFamily: "var(--font-mono)",
                      color: c, background: a ? "var(--bg-active)" : "transparent", transition: "all var(--dur)",
                    }} onMouseEnter={e => { if (!a) e.currentTarget.style.background = "var(--bg-hover)"; }}
                       onMouseLeave={e => { e.currentTarget.style.background = a ? "var(--bg-active)" : "transparent"; }}>
                      <span style={{ width: 7, height: 7, borderRadius: "var(--r-full)", background: c, flexShrink: 0 }}/> {m}
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {/* URL input */}
          <input type="text" value={draft.url} onChange={e => updateDraft({ url: e.target.value })}
            placeholder="https://api.example.com/v1/resource"
            style={{
              flex: 1, padding: "10px var(--sp-4)", background: "transparent", border: "none", outline: "none",
              fontFamily: "var(--font-mono)", fontSize: "var(--fs-md)", color: "var(--text-primary)",
              letterSpacing: "-0.01em",
            }}
          />

          {/* Save */}
          {dirty && (
            <button onClick={handleSave} disabled={saving} className="anim-fade-in" style={{
              padding: "8px var(--sp-4)", borderRadius: "var(--r-md)",
              fontSize: "var(--fs-sm)", fontWeight: 600,
              color: "var(--green)",
              background: "color-mix(in srgb, var(--green) 8%, transparent)",
              display: "flex", alignItems: "center", gap: "6px",
              transition: "all var(--dur)",
            }}
              onMouseEnter={e => { e.currentTarget.style.background = "color-mix(in srgb, var(--green) 14%, transparent)"; }}
              onMouseLeave={e => { e.currentTarget.style.background = "color-mix(in srgb, var(--green) 8%, transparent)"; }}
            >
              {saving ? <Loader /> : <Check />} {saving ? "Saving…" : "Save"}
            </button>
          )}

          {/* Send CTA */}
          <button onClick={handleExecute} disabled={loading} className="btn-send" style={{
            display: "flex", alignItems: "center", gap: "var(--sp-2)",
            padding: "10px var(--sp-6)", marginLeft: "var(--sp-1)",
            fontSize: "var(--fs-sm)",
          }}>
            {loading ? <Loader /> : <Send />} {loading ? "Sending…" : "Send"}
          </button>
        </div>
      </div>

      {/* ═══ SPLIT PANES ═══ */}
      <div style={{ flex: 1, display: "flex", overflow: "hidden" }}>

        {/* LEFT: Request Editor */}
        <div style={{ width: "50%", display: "flex", flexDirection: "column", overflow: "hidden", borderRight: "1px solid var(--border-subtle)" }}>
          {/* Tabs */}
          <div style={{
            display: "flex", alignItems: "center", gap: "var(--sp-1)",
            padding: "var(--sp-2) var(--sp-4)",
            borderBottom: "1px solid var(--border-subtle)", background: "var(--bg-surface)",
          }}>
            <PillTab active={reqTab === "headers"} onClick={() => setReqTab("headers")}>
              Headers{headerPairs.filter(p => p.enabled && p.key).length > 0 && <PillCount>{headerPairs.filter(p => p.enabled && p.key).length}</PillCount>}
            </PillTab>
            <PillTab active={reqTab === "body"} onClick={() => setReqTab("body")}>
              Body{bodyType !== "none" && <PillDot color="var(--blue)" />}
            </PillTab>
            <PillTab active={reqTab === "assertions"} onClick={() => setReqTab("assertions")}>
              Tests{(draft.assertions ?? []).length > 0 && <PillCount>{draft.assertions.length}</PillCount>}
            </PillTab>
            <PillTab active={reqTab === "scripts"} onClick={() => setReqTab("scripts")}>Scripts</PillTab>
            <div style={{ flex: 1 }} />
            <button onClick={handleDelete} className="btn-ghost" style={{
              fontSize: "var(--fs-xs)", color: "var(--text-muted)",
              display: "flex", alignItems: "center", gap: "var(--sp-1)",
              padding: "var(--sp-1) var(--sp-2)",
            }}
              onMouseEnter={e => { e.currentTarget.style.color = "var(--red)"; }}
              onMouseLeave={e => { e.currentTarget.style.color = "var(--text-muted)"; }}
            >
              <X /> Delete
            </button>
          </div>

          {/* Content */}
          <div style={{ flex: 1, overflow: "auto", padding: "var(--sp-5) var(--sp-6)" }}>
            {reqTab === "headers" && <KeyValueEditor pairs={headerPairs} onChange={handleHeadersChange} keyPlaceholder="Header" valuePlaceholder="Value" />}
            {reqTab === "body" && <BodyEditor bodyType={bodyType} bodyText={bodyText} formPairs={formPairs} onTypeChange={t => { setBodyType(t); setDirty(true); }} onTextChange={t => { setBodyText(t); setDirty(true); }} onFormChange={p => { setFormPairs(p); setDirty(true); }} />}
            {reqTab === "assertions" && <AssertionsEditor assertions={draft.assertions ?? []} onChange={a => updateDraft({ assertions: a })} />}
            {reqTab === "scripts" && <ScriptsEditor pre={draft.pre_request_script} post={draft.post_response_script} onPreChange={v => updateDraft({ pre_request_script: v || null })} onPostChange={v => updateDraft({ post_response_script: v || null })} />}
          </div>
        </div>

        {/* RIGHT: Response */}
        <div style={{ width: "50%", display: "flex", flexDirection: "column", overflow: "hidden" }}>
          {error && (
            <div className="anim-fade-in" style={{
              margin: "var(--sp-4) var(--sp-5) 0",
              padding: "var(--sp-3) var(--sp-4)", borderRadius: "var(--r-lg)",
              fontSize: "var(--fs-sm)", display: "flex", alignItems: "center", gap: "var(--sp-3)",
              background: "color-mix(in srgb, var(--red) 6%, transparent)",
              border: "1px solid color-mix(in srgb, var(--red) 15%, transparent)",
              color: "var(--red)", lineHeight: "var(--lh-normal)",
            }}>
              <AlertTriangle /> {error}
            </div>
          )}
          {response ? (
            <ResponseView response={response} resTab={resTab} setResTab={setResTab} copied={copied} onCopy={handleCopyBody} />
          ) : !error ? (
            <div style={{
              flex: 1, display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center",
              gap: "var(--sp-4)",
            }}>
              <div style={{
                width: 56, height: 56, borderRadius: "var(--r-xl)",
                background: "var(--bg-surface)", border: "1px solid var(--border-subtle)",
                display: "flex", alignItems: "center", justifyContent: "center",
              }}>
                <svg width={22} height={22} viewBox="0 0 24 24" fill="none" stroke="var(--text-muted)" strokeWidth={1.2} strokeLinecap="round" strokeLinejoin="round">
                  <line x1="22" y1="2" x2="11" y2="13"/><polygon points="22 2 15 22 11 13 2 9 22 2"/>
                </svg>
              </div>
              <div style={{ textAlign: "center" }}>
                <p style={{ fontSize: "var(--fs-sm)", color: "var(--text-tertiary)", marginBottom: "var(--sp-1)" }}>
                  Response will appear here
                </p>
                <p style={{ fontSize: "var(--fs-xs)", color: "var(--text-muted)" }}>
                  Press <span className="kbd">⌘↵</span> to send
                </p>
              </div>
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

/* ═══════════════════════════════════════════════════════════════ */

const BODY_TYPES = [{ value: "none", label: "None" }, { value: "json", label: "JSON" }, { value: "text", label: "Text" }, { value: "form_urlencoded", label: "Form" }] as const;

function BodyEditor({ bodyType, bodyText, formPairs, onTypeChange, onTextChange, onFormChange }: { bodyType: string; bodyText: string; formPairs: KVPair[]; onTypeChange: (t: any) => void; onTextChange: (t: string) => void; onFormChange: (p: KVPair[]) => void }) {
  return (
    <div>
      <div style={{ display: "flex", gap: "var(--sp-1)", marginBottom: "var(--sp-5)" }}>
        {BODY_TYPES.map(bt => <button key={bt.value} className="tab-pill" data-active={String(bodyType === bt.value)} onClick={() => onTypeChange(bt.value)}>{bt.label}</button>)}
      </div>
      {bodyType === "none" && (
        <div style={{ padding: "var(--sp-12) 0", textAlign: "center" }}>
          <p style={{ fontSize: "var(--fs-sm)", color: "var(--text-muted)" }}>This request has no body</p>
          <p style={{ fontSize: "var(--fs-xs)", color: "var(--text-ghost)", marginTop: "var(--sp-1)" }}>Select a body type above to add content</p>
        </div>
      )}
      {(bodyType === "json" || bodyType === "text") && (
        <textarea value={bodyText} onChange={e => onTextChange(e.target.value)} rows={18} spellCheck={false} className="input-base font-mono"
          style={{
            width: "100%", resize: "vertical",
            padding: "var(--sp-4) var(--sp-5)", fontSize: "var(--fs-sm)",
            lineHeight: "var(--lh-relaxed)", borderRadius: "var(--r-lg)",
          }}
          placeholder={bodyType === "json" ? '{\n  "key": "value"\n}' : "Plain text body…"} />
      )}
      {bodyType === "form_urlencoded" && <KeyValueEditor pairs={formPairs} onChange={onFormChange} keyPlaceholder="Field" valuePlaceholder="Value" />}
    </div>
  );
}

function AssertionsEditor({ assertions, onChange }: { assertions: Assertion[]; onChange: (a: Assertion[]) => void }) {
  const upd = (i: number, p: Partial<Assertion>) => onChange(assertions.map((a, j) => j === i ? { ...a, ...p } : a));
  const rm = (i: number) => onChange(assertions.filter((_, j) => j !== i));
  return (
    <div>
      {assertions.map((a, i) => (
        <div key={i} className="card" style={{ padding: "var(--sp-4) var(--sp-5)", marginBottom: "var(--sp-3)", position: "relative" }}>
          <button onClick={() => rm(i)} className="btn-ghost" style={{
            position: "absolute", top: "var(--sp-2)", right: "var(--sp-2)",
            opacity: 0, color: "var(--red)", transition: "opacity var(--dur)",
          }}
            onMouseEnter={e => { e.currentTarget.style.opacity = "1"; }}
            onMouseLeave={e => { e.currentTarget.style.opacity = "0"; }}
          ><X /></button>
          <input type="text" value={a.description} onChange={e => upd(i, { description: e.target.value })} placeholder="Assertion description…"
            style={{ width: "100%", background: "transparent", border: "none", outline: "none", color: "var(--text-primary)", fontSize: "var(--fs-sm)", fontWeight: 500, marginBottom: "var(--sp-3)" }} />
          <div style={{ display: "flex", gap: "var(--sp-2)", flexWrap: "wrap" }}>
            <MiniSel value={a.source} opts={["status_code","body","header","response_time"]} onChange={v => upd(i, { source: v as any })} />
            {(a.source === "body" || a.source === "header") && <input type="text" value={a.path ?? ""} onChange={e => upd(i, { path: e.target.value || null })} placeholder={a.source === "body" ? "$.path" : "Header"} className="input-base font-mono" style={{ width: 130, padding: "6px var(--sp-3)", fontSize: "var(--fs-2xs)" }} />}
            <MiniSel value={a.comparison} opts={["equals","not_equals","greater_than","less_than","contains","not_contains","exists","not_exists","matches"]} onChange={v => upd(i, { comparison: v })} />
            {!["exists","not_exists"].includes(a.comparison) && <input type="text" value={typeof a.target === "string" ? a.target : JSON.stringify(a.target)} onChange={e => { let v: unknown = e.target.value; try { v = JSON.parse(e.target.value); } catch {} upd(i, { target: v }); }} placeholder="Expected" className="input-base font-mono" style={{ flex: 1, minWidth: 80, padding: "6px var(--sp-3)", fontSize: "var(--fs-2xs)", color: "var(--green)" }} />}
          </div>
        </div>
      ))}
      <button onClick={() => onChange([...assertions, { description: "", source: "status_code", path: null, comparison: "equals", target: 200 }])}
        style={{
          width: "100%", display: "flex", alignItems: "center", justifyContent: "center", gap: "var(--sp-2)",
          padding: "var(--sp-4)", borderRadius: "var(--r-lg)", marginTop: "var(--sp-2)",
          border: "1.5px dashed var(--border-default)", color: "var(--text-muted)",
          fontSize: "var(--fs-sm)", fontWeight: 500, transition: "all var(--dur-normal)",
        }}
        onMouseEnter={e => { e.currentTarget.style.color = "var(--blue)"; e.currentTarget.style.borderColor = "var(--blue)"; e.currentTarget.style.background = "var(--bg-selected)"; }}
        onMouseLeave={e => { e.currentTarget.style.color = "var(--text-muted)"; e.currentTarget.style.borderColor = "var(--border-default)"; e.currentTarget.style.background = "transparent"; }}>
        <svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5}><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg> Add assertion
      </button>
    </div>
  );
}

function ScriptsEditor({ pre, post, onPreChange, onPostChange }: { pre: string | null; post: string | null; onPreChange: (v: string) => void; onPostChange: (v: string) => void }) {
  return (
    <div>
      <div style={{ marginBottom: "var(--sp-6)" }}>
        <label className="label" style={{ marginBottom: "var(--sp-2)", display: "block" }}>Pre-request Script</label>
        <textarea value={pre ?? ""} onChange={e => onPreChange(e.target.value)} rows={8} spellCheck={false} className="input-base font-mono"
          style={{ width: "100%", resize: "vertical", padding: "var(--sp-4) var(--sp-5)", fontSize: "var(--fs-xs)", lineHeight: "var(--lh-relaxed)", borderRadius: "var(--r-lg)" }} placeholder="// Runs before send" />
      </div>
      <div>
        <label className="label" style={{ marginBottom: "var(--sp-2)", display: "block" }}>Post-response Script</label>
        <textarea value={post ?? ""} onChange={e => onPostChange(e.target.value)} rows={8} spellCheck={false} className="input-base font-mono"
          style={{ width: "100%", resize: "vertical", padding: "var(--sp-4) var(--sp-5)", fontSize: "var(--fs-xs)", lineHeight: "var(--lh-relaxed)", borderRadius: "var(--r-lg)" }} placeholder="// Runs after response" />
      </div>
    </div>
  );
}

/* ═══ RESPONSE VIEW ═══ */

function ResponseView({ response, resTab, setResTab, copied, onCopy }: { response: ExecutionResponse; resTab: ResTab; setResTab: (t: ResTab) => void; copied: boolean; onCopy: () => void }) {
  const sc = response.status < 300 ? "var(--green)" : response.status < 400 ? "var(--amber)" : "var(--red)";

  return (
    <>
      {/* Status header */}
      <div className="anim-fade-in" style={{
        display: "flex", alignItems: "center", gap: "var(--sp-4)",
        padding: "var(--sp-4) var(--sp-6)",
        borderBottom: "1px solid var(--border-subtle)", background: "var(--bg-surface)",
      }}>
        <span style={{
          fontFamily: "var(--font-mono)", fontWeight: 700, fontSize: "var(--fs-2xl)",
          padding: "var(--sp-1) var(--sp-4)", borderRadius: "var(--r-md)",
          color: sc,
          background: `color-mix(in srgb, ${sc} 8%, transparent)`,
          boxShadow: `0 0 12px color-mix(in srgb, ${sc} 8%, transparent)`,
          lineHeight: "var(--lh-tight)",
          letterSpacing: "-0.02em",
        }}>{response.status}</span>
        <div>
          <span style={{ fontSize: "var(--fs-sm)", fontWeight: 500, color: "var(--text-secondary)" }}>{response.statusText}</span>
          <div style={{ display: "flex", gap: "var(--sp-3)", marginTop: 2 }}>
            <span style={{ display: "flex", alignItems: "center", gap: "var(--sp-1)", fontSize: "var(--fs-xs)", fontFamily: "var(--font-mono)", color: "var(--text-tertiary)" }}>
              <Clock /> {response.elapsedMs}ms
            </span>
            <span style={{ fontSize: "var(--fs-xs)", fontFamily: "var(--font-mono)", color: "var(--text-tertiary)" }}>
              {fmtB(response.bodySizeBytes)}
            </span>
          </div>
        </div>
      </div>

      {/* Response tabs */}
      <div style={{
        display: "flex", alignItems: "center", gap: "var(--sp-1)",
        padding: "var(--sp-2) var(--sp-4)",
        borderBottom: "1px solid var(--border-subtle)", background: "var(--bg-surface)",
      }}>
        <PillTab active={resTab === "body"} onClick={() => setResTab("body")}>Body</PillTab>
        <PillTab active={resTab === "headers"} onClick={() => setResTab("headers")}>Headers <PillCount>{Object.keys(response.headers).length}</PillCount></PillTab>
        <PillTab active={resTab === "assertions"} onClick={() => setResTab("assertions")}>Tests{response.assertions.length > 0 && <TBadge r={response.assertions} />}</PillTab>
        <PillTab active={resTab === "receipt"} onClick={() => setResTab("receipt")}>Receipt</PillTab>
        {resTab === "body" && response.body && (
          <button onClick={onCopy} className="btn-ghost" style={{
            marginLeft: "auto", fontSize: "var(--fs-xs)",
            color: copied ? "var(--green)" : "var(--text-muted)",
            display: "flex", alignItems: "center", gap: "var(--sp-1)",
          }}>{copied ? <><Check /> Copied</> : <><Copy /> Copy</>}</button>
        )}
      </div>

      {/* Response body */}
      <div className="anim-fade-in" style={{ flex: 1, overflow: "auto", padding: "var(--sp-5) var(--sp-6)" }}>
        {resTab === "body" && <ResBody body={response.body} />}
        {resTab === "headers" && <ResHdr headers={response.headers} />}
        {resTab === "assertions" && <ResAss results={response.assertions} allPassed={response.allPassed} />}
        {resTab === "receipt" && <ResRcpt hash={response.receiptHash} elapsed={response.elapsedMs} status={response.status} />}
      </div>
    </>
  );
}

function ResBody({ body }: { body: string | null }) {
  if (!body) return <Empty>No response body</Empty>;
  let pretty = body;
  try { pretty = JSON.stringify(JSON.parse(body), null, 2); } catch {}
  const isJson = pretty !== body || body.startsWith("{") || body.startsWith("[");
  return (
    <pre className="font-mono" style={{
      fontSize: "var(--fs-sm)", lineHeight: "var(--lh-relaxed)",
      whiteSpace: "pre-wrap", wordBreak: "break-word", color: "var(--text-primary)",
      padding: "var(--sp-4) var(--sp-5)", borderRadius: "var(--r-lg)",
      background: "var(--bg-inset)", border: "1px solid var(--border-subtle)",
    }}
      {...(isJson ? { dangerouslySetInnerHTML: { __html: synHL(pretty) } } : { children: pretty })}
    />
  );
}

function ResHdr({ headers }: { headers: Record<string, string> }) {
  const ks = Object.entries(headers);
  return (
    <div style={{ borderRadius: "var(--r-lg)", border: "1px solid var(--border-subtle)", overflow: "hidden" }}>
      {ks.map(([k, v], i) => (
        <div key={k} style={{
          display: "flex", gap: "var(--sp-4)", padding: "var(--sp-3) var(--sp-5)",
          borderBottom: i < ks.length - 1 ? "1px solid var(--border-subtle)" : "none",
          background: i % 2 ? "rgba(255,255,255,0.01)" : "transparent",
          transition: "background var(--dur)",
        }}
          onMouseEnter={e => { e.currentTarget.style.background = "var(--bg-hover)"; }}
          onMouseLeave={e => { e.currentTarget.style.background = i % 2 ? "rgba(255,255,255,0.01)" : "transparent"; }}
        >
          <span className="font-mono" style={{ fontSize: "var(--fs-xs)", fontWeight: 500, color: "var(--purple)", minWidth: 170, flexShrink: 0 }}>{k}</span>
          <span className="font-mono" style={{ fontSize: "var(--fs-xs)", color: "var(--text-primary)", wordBreak: "break-all" }}>{v}</span>
        </div>
      ))}
    </div>
  );
}

function ResAss({ results, allPassed }: { results: AssertionResult[]; allPassed: boolean }) {
  if (results.length === 0) return <Empty>No assertions to evaluate</Empty>;
  const p = results.filter(r => r.passed).length;
  const c = allPassed ? "var(--green)" : "var(--red)";
  return (
    <div>
      <div style={{
        display: "flex", alignItems: "center", gap: "var(--sp-3)",
        padding: "var(--sp-4) var(--sp-5)", borderRadius: "var(--r-lg)", marginBottom: "var(--sp-4)",
        background: `color-mix(in srgb, ${c} 5%, transparent)`, border: `1px solid color-mix(in srgb, ${c} 12%, transparent)`,
      }}>
        <span style={{ color: c }}>{allPassed ? <Check /> : <AlertTriangle />}</span>
        <span style={{ fontSize: "var(--fs-sm)", fontWeight: 500, color: c }}>{allPassed ? "All tests passed" : `${p} of ${results.length} passed`}</span>
      </div>
      {results.map((r, i) => (
        <div key={i} className="card" style={{ display: "flex", alignItems: "flex-start", gap: "var(--sp-3)", padding: "var(--sp-4) var(--sp-5)", marginBottom: "var(--sp-2)" }}>
          <span style={{ color: r.passed ? "var(--green)" : "var(--red)", flexShrink: 0, marginTop: 1 }}>{r.passed ? <Check /> : <X />}</span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontSize: "var(--fs-sm)", fontWeight: 500, color: r.passed ? "var(--text-primary)" : "var(--red)" }}>{r.description}</div>
            {!r.passed && r.actualValue && <div className="font-mono" style={{ fontSize: "var(--fs-2xs)", marginTop: "var(--sp-2)", padding: "var(--sp-2) var(--sp-3)", borderRadius: "var(--r-sm)", background: "var(--bg-raised)", color: "var(--text-secondary)" }}>got: {r.actualValue}</div>}
          </div>
        </div>
      ))}
    </div>
  );
}

function ResRcpt({ hash, elapsed, status }: { hash: string; elapsed: number; status: number }) {
  return (
    <div>
      <div style={{ marginBottom: "var(--sp-6)" }}>
        <label className="label" style={{ marginBottom: "var(--sp-2)", display: "block" }}>SHA-256 Hash</label>
        <div className="font-mono" style={{
          fontSize: "var(--fs-xs)", padding: "var(--sp-4) var(--sp-5)", borderRadius: "var(--r-lg)",
          wordBreak: "break-all", background: "var(--bg-inset)", border: "1px solid var(--border-subtle)",
          color: "var(--text-primary)", lineHeight: "var(--lh-relaxed)",
        }}>{hash}</div>
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "var(--sp-5)" }}>
        <div><label className="label" style={{ marginBottom: "var(--sp-2)", display: "block" }}>Status</label><span className="font-mono" style={{ fontSize: "var(--fs-lg)", color: "var(--text-primary)" }}>{status}</span></div>
        <div><label className="label" style={{ marginBottom: "var(--sp-2)", display: "block" }}>Duration</label><span className="font-mono" style={{ fontSize: "var(--fs-lg)", color: "var(--text-primary)" }}>{elapsed}ms</span></div>
      </div>
    </div>
  );
}

/* ═══ ATOMS ═══ */

function PillTab({ active, onClick, children }: { active: boolean; onClick: () => void; children: React.ReactNode }) {
  return <button className="tab-pill" data-active={String(active)} onClick={onClick}>{children}</button>;
}
function PillCount({ children }: { children: React.ReactNode }) {
  return <span style={{ fontSize: "var(--fs-2xs)", fontFamily: "var(--font-mono)", padding: "2px 6px", borderRadius: "var(--r-full)", background: "var(--bg-active)", color: "var(--text-tertiary)" }}>{children}</span>;
}
function PillDot({ color }: { color: string }) {
  return <span style={{ width: 6, height: 6, borderRadius: "var(--r-full)", background: color }} />;
}
function TBadge({ r }: { r: AssertionResult[] }) {
  const p = r.filter(x => x.passed).length; const a = p === r.length; const c = a ? "var(--green)" : "var(--red)";
  return <span style={{ fontSize: "var(--fs-2xs)", fontFamily: "var(--font-mono)", padding: "2px 6px", borderRadius: "var(--r-full)", background: `color-mix(in srgb, ${c} 10%, transparent)`, color: c }}>{p}/{r.length}</span>;
}
function MiniSel({ value, opts, onChange }: { value: string; opts: string[]; onChange: (v: string) => void }) {
  return <select value={value} onChange={e => onChange(e.target.value)} className="input-base font-mono" style={{
    padding: "6px var(--sp-8) 6px var(--sp-3)", fontSize: "var(--fs-2xs)", cursor: "pointer", color: "var(--amber)", appearance: "none",
    backgroundImage: `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='8' height='5' viewBox='0 0 8 5'%3E%3Cpath d='M1 1l3 3 3-3' stroke='%23555e76' fill='none' stroke-width='1.2'/%3E%3C/svg%3E")`,
    backgroundRepeat: "no-repeat", backgroundPosition: "right 8px center",
  }}>{opts.map(o => <option key={o} value={o}>{o}</option>)}</select>;
}
function Empty({ children }: { children: React.ReactNode }) {
  return <div style={{ padding: "var(--sp-12) 0", textAlign: "center", fontSize: "var(--fs-sm)", color: "var(--text-muted)" }}>{children}</div>;
}

function fmtB(b: number): string { return b < 1024 ? `${b} B` : b < 1048576 ? `${(b / 1024).toFixed(1)} KB` : `${(b / 1048576).toFixed(1)} MB`; }

function synHL(j: string): string {
  return j.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(
    /("(\\u[a-zA-Z0-9]{4}|\\[^u]|[^\\"])*"(\s*:)?|\b(true|false|null)\b|-?\d+(?:\.\d*)?(?:[eE][+-]?\d+)?)/g,
    m => { let c = "var(--amber)"; if (/^"/.test(m)) c = /:$/.test(m) ? "var(--cyan)" : "var(--green)"; else if (/true|false/.test(m)) c = "var(--purple)"; else if (/null/.test(m)) c = "var(--text-muted)"; return `<span style="color:${c}">${m}</span>`; }
  );
}
