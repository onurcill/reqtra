import { useState, useEffect, useCallback, useRef } from "react";
import * as api from "./lib/api";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import type { CollectionEntry, CollectionInfo, Request, GrpcRequest } from "./lib/types";

import { BranchIndicator } from "./components/BranchIndicator";
import { EnvironmentSelector } from "./components/EnvironmentSelector";
import { CollectionSidebar } from "./components/CollectionSidebar";
import { RequestPanel } from "./components/RequestPanel";
import { GrpcPanel } from "./components/GrpcPanel";
import { ImportDialog } from "./components/ImportDialog";
import { EnvironmentPanel } from "./components/EnvironmentPanel";
import { ToastProvider, useToast } from "./components/Toast";
import { Zap, Keyboard } from "./components/Icons";

/* ─── Recent Collections (persisted in WebView localStorage) ─── */
interface RecentCollection {
  name: string;
  path: string;
  openedAt: number;
}

function getRecentCollections(): RecentCollection[] {
  try { return JSON.parse(localStorage.getItem("apiclient:recent") ?? "[]"); } catch { return []; }
}
function addRecentCollection(name: string, path: string) {
  const recent = getRecentCollections().filter((r) => r.path !== path);
  recent.unshift({ name, path, openedAt: Date.now() });
  localStorage.setItem("apiclient:recent", JSON.stringify(recent.slice(0, 8)));
}
function removeRecentCollection(path: string) {
  const recent = getRecentCollections().filter((r) => r.path !== path);
  localStorage.setItem("apiclient:recent", JSON.stringify(recent));
}

/* ─── Tab ─── */
interface Tab {
  id: string;
  name: string;
  method?: string;
  type: "rest" | "grpc" | "env";
  path: string;
  dirty?: boolean;
}

/* ─── Root App ─── */
export default function App() {
  return (
    <ToastProvider>
      <AppInner />
    </ToastProvider>
  );
}

function AppInner() {
  const [collection, setCollection] = useState<CollectionInfo | null>(null);
  const [entries, setEntries] = useState<CollectionEntry[]>([]);
  const [selectedEntry, setSelectedEntry] = useState<CollectionEntry | null>(null);
  const [selectedRequest, setSelectedRequest] = useState<Request | null>(null);
  const [selectedGrpcRequest, setSelectedGrpcRequest] = useState<GrpcRequest | null>(null);
  const [activeEnv, setActiveEnv] = useState<string | null>(null);
  const [showImport, setShowImport] = useState(false);
  const [environments, setEnvironments] = useState<import("./lib/types").EnvironmentInfo[]>([]);
  const [branchTransition, setBranchTransition] = useState<{
    from: string | null; to: string | null; active: boolean;
  } | null>(null);

  // Tabs
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string | null>(null);

  // Sidebar resize
  const [sidebarWidth, setSidebarWidth] = useState(260);
  const resizing = useRef(false);

  const toast = useToast();

  /* ─── Sidebar Resize ─── */
  const startResize = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    resizing.current = true;
    const startX = e.clientX;
    const startWidth = sidebarWidth;
    const onMove = (ev: MouseEvent) => {
      if (!resizing.current) return;
      const delta = ev.clientX - startX;
      setSidebarWidth(Math.max(200, Math.min(400, startWidth + delta)));
    };
    const onUp = () => { resizing.current = false; document.removeEventListener("mousemove", onMove); document.removeEventListener("mouseup", onUp); };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  }, [sidebarWidth]);

  /* ─── Tauri Event Listeners ─── */
  useEffect(() => {
    if (!collection) return;
    const unlistenBranch = listen<{ branch: string | null; previousBranch: string | null }>(
      "branch-changed",
      async (event) => {
        const { branch, previousBranch } = event.payload;
        setBranchTransition({ from: previousBranch, to: branch, active: true });
        toast.info("Branch switched", `Now on ${branch ?? "detached HEAD"}`);
        try {
          const newEntries = await api.refreshEntries();
          setEntries(newEntries);
        } catch {}
        setSelectedEntry(null); setSelectedRequest(null); setSelectedGrpcRequest(null);
        setTabs([]); setActiveTabId(null);
        setCollection((prev) => prev ? { ...prev, currentBranch: branch } : prev);
        setTimeout(() => setBranchTransition(null), 1200);
      }
    );
    const unlistenHead = listen("head-changed", async () => {
      try { setEntries(await api.refreshEntries()); } catch {}
    });
    const unlistenCollection = listen("collection-changed", async () => {
      try { setEntries(await api.refreshEntries()); } catch {}
      if (selectedEntry?.entry_type === "rest_request") {
        try { setSelectedRequest(await api.loadRequest(selectedEntry.path)); }
        catch { setSelectedEntry(null); setSelectedRequest(null); setSelectedGrpcRequest(null); }
      }
    });
    return () => {
      unlistenBranch.then((fn) => fn());
      unlistenHead.then((fn) => fn());
      unlistenCollection.then((fn) => fn());
    };
  }, [collection, selectedEntry]);

  /* ─── Tab management ─── */
  const openTab = useCallback((entry: CollectionEntry) => {
    const type = entry.entry_type === "grpc_request" ? "grpc" : entry.entry_type === "environment" ? "env" : "rest";
    setTabs((prev) => {
      const exists = prev.find((t) => t.id === entry.id);
      if (exists) return prev;
      return [...prev, { id: entry.id, name: entry.name, method: entry.method ?? undefined, type, path: entry.path }];
    });
    setActiveTabId(entry.id);
  }, []);

  const closeTab = useCallback((tabId: string) => {
    setTabs((prev) => {
      const idx = prev.findIndex((t) => t.id === tabId);
      const next = prev.filter((t) => t.id !== tabId);
      if (tabId === activeTabId) {
        const newActive = next[Math.min(idx, next.length - 1)];
        setActiveTabId(newActive?.id ?? null);
        if (!newActive) {
          setSelectedEntry(null); setSelectedRequest(null); setSelectedGrpcRequest(null);
        }
      }
      return next;
    });
  }, [activeTabId]);

  // When active tab changes, load the corresponding request
  useEffect(() => {
    if (!activeTabId) return;
    const tab = tabs.find((t) => t.id === activeTabId);
    if (!tab) return;
    const entry = entries.find((e) => e.id === tab.id);
    if (!entry) return;
    setSelectedEntry(entry);
    if (tab.type === "rest") {
      setSelectedGrpcRequest(null);
      api.loadRequest(entry.path).then(setSelectedRequest).catch(() => setSelectedRequest(null));
    } else if (tab.type === "grpc") {
      setSelectedRequest(null);
      api.loadGrpcRequest(entry.path).then(setSelectedGrpcRequest).catch(() => setSelectedGrpcRequest(null));
    }
  }, [activeTabId, tabs, entries]);

  const handleSelectEntry = async (entry: CollectionEntry) => {
    openTab(entry);
    // Also load directly for immediate response
    setSelectedEntry(entry);
    if (entry.entry_type === "rest_request") {
      setSelectedGrpcRequest(null);
      try { setSelectedRequest(await api.loadRequest(entry.path)); }
      catch { setSelectedRequest(null); }
    } else if (entry.entry_type === "grpc_request") {
      setSelectedRequest(null);
      try { setSelectedGrpcRequest(await api.loadGrpcRequest(entry.path)); }
      catch { setSelectedGrpcRequest(null); }
    } else {
      setSelectedRequest(null); setSelectedGrpcRequest(null);
    }
  };

  const refreshEntries = useCallback(async () => {
    try { setEntries(await api.refreshEntries()); } catch {}
    try { setEnvironments(await api.listEnvironments()); } catch {}
  }, []);

  const handleCollectionOpened = async (info: CollectionInfo) => {
    setCollection(info);
    addRecentCollection(info.name, info.rootPath);
    setEntries(await api.listEntries());
    try { setActiveEnv(await api.getActiveEnvironment()); } catch {}
    try { setEnvironments(await api.listEnvironments()); } catch {}
  };

  const handleCloseCollection = async () => {
    try { await api.closeCollection(); } catch {}
    setCollection(null); setEntries([]); setSelectedEntry(null);
    setSelectedRequest(null); setSelectedGrpcRequest(null);
    setActiveEnv(null); setTabs([]); setActiveTabId(null);
  };

  /* ─── New Request ─── */
  const handleNewRequest = async (folder: string) => {
    const id = "req_" + crypto.getRandomValues(new Uint8Array(6)).reduce((s, b) => s + b.toString(16).padStart(2, "0"), "");
    const newReq: Request = {
      format_version: 1, id, name: "New Request", method: "GET", url: "{{base_url}}/",
      headers: { Accept: "application/json" }, body: { type: "none" },
      assertions: [], tags: [], description: null,
      pre_request_script: null, post_response_script: null, timeout_ms: 30000,
    };
    try {
      await api.saveRequest(folder, newReq);
      const newEntries = await api.refreshEntries();
      setEntries(newEntries);
      const found = newEntries.find((e) => e.id === id);
      if (found) {
        openTab(found);
        setSelectedEntry(found);
        setSelectedRequest(newReq);
      }
      toast.success("Request created");
    } catch (e) {
      toast.error("Failed to create request");
    }
  };

  const handleNewGrpcRequest = async (folder: string) => {
    const id = "grpc_" + crypto.getRandomValues(new Uint8Array(6)).reduce((s, b) => s + b.toString(16).padStart(2, "0"), "");
    const newReq: GrpcRequest = {
      format_version: 1, id, name: "New gRPC Call", service: "package.ServiceName",
      method: "MethodName", proto_file: "schemas/proto/service.proto",
      target: "{{grpc_host}}:{{grpc_port}}", call_type: "unary", payload: {},
      metadata: {}, deadline_ms: 10000, tls: { enabled: true, skip_verify: false },
      assertions: [], tags: [],
    };
    try {
      await api.saveGrpcRequest(folder, newReq);
      const newEntries = await api.refreshEntries();
      setEntries(newEntries);
      const found = newEntries.find((e) => e.id === id);
      if (found) {
        openTab(found);
        setSelectedEntry(found);
        setSelectedGrpcRequest(newReq);
        setSelectedRequest(null);
      }
      toast.success("gRPC request created");
    } catch (e) {
      toast.error("Failed to create gRPC request");
    }
  };

  const handleSaved = useCallback(async () => {
    const e = await api.refreshEntries();
    setEntries(e);
    if (selectedRequest?.id) {
      const found = e.find((en) => en.id === selectedRequest.id);
      if (found) {
        setSelectedEntry(found);
        try { setSelectedRequest(await api.loadRequest(found.path)); } catch {}
        // Update tab name
        setTabs((prev) => prev.map((t) => t.id === found.id ? { ...t, name: found.name, method: found.method ?? undefined } : t));
      }
    }
    toast.success("Saved");
  }, [selectedRequest?.id, toast]);

  const handleDeleted = useCallback(async () => {
    if (selectedEntry) closeTab(selectedEntry.id);
    setSelectedEntry(null); setSelectedRequest(null); setSelectedGrpcRequest(null);
    await refreshEntries();
    toast.info("Request deleted");
  }, [refreshEntries, selectedEntry, closeTab, toast]);

  const handleImportComplete = useCallback(async () => {
    setShowImport(false);
    await refreshEntries();
    toast.success("Import complete", "Requests and environments added");
  }, [refreshEntries, toast]);

  /* ─── Keyboard shortcuts ─── */
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      // Ctrl+W close tab
      if (e.key === "w" && (e.metaKey || e.ctrlKey) && activeTabId) {
        e.preventDefault();
        closeTab(activeTabId);
      }
      // Ctrl+I import
      if (e.key === "i" && (e.metaKey || e.ctrlKey) && e.shiftKey && collection) {
        e.preventDefault();
        setShowImport(true);
      }
    };
    document.addEventListener("keydown", handler);
    return () => document.removeEventListener("keydown", handler);
  }, [activeTabId, closeTab, collection]);

  if (!collection) {
    return <WelcomeScreen onOpened={handleCollectionOpened} />;
  }

  const restCount = entries.filter(e => e.entry_type === "rest_request").length;
  const grpcCount = entries.filter(e => e.entry_type === "grpc_request").length;

  return (
    <div className="h-screen flex flex-col" style={{ background: "var(--bg-base)" }}>
      {/* ═══ Top Bar ═══ */}
      <header
        style={{
          display: "flex", alignItems: "center", gap: "var(--sp-3)",
          padding: "0 var(--sp-5)",
          height: 48, flexShrink: 0, userSelect: "none",
          background: "var(--bg-surface)",
          borderBottom: "1px solid var(--border-subtle)",
        }}
        data-tauri-drag-region
      >
        <button
          onClick={handleCloseCollection}
          className="w-6 h-6 flex items-center justify-center rounded-md shrink-0 transition-colors"
          style={{ color: "var(--text-muted)" }}
          onMouseEnter={(e) => { e.currentTarget.style.color = "var(--text-primary)"; e.currentTarget.style.background = "var(--bg-hover)"; }}
          onMouseLeave={(e) => { e.currentTarget.style.color = "var(--text-muted)"; e.currentTarget.style.background = "transparent"; }}
          title="Close collection"
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"><path d="M19 12H5"/><path d="M12 19l-7-7 7-7"/></svg>
        </button>

        <div className="flex items-center gap-2 min-w-0">
          <div className="w-5 h-5 rounded flex items-center justify-center shrink-0" style={{ background: "rgba(77,155,255,0.15)" }}>
            <Zap />
          </div>
          <span className="text-[13px] font-semibold truncate" style={{ color: "var(--text-primary)" }}>
            {collection.name}
          </span>
          <span className="text-[10px] font-mono" style={{ color: "var(--text-muted)" }}>
            {restCount + grpcCount} requests
          </span>
        </div>

        <div className="flex-1" />

        <button
          onClick={() => setShowImport(true)}
          className="px-2.5 py-1 rounded-md text-[10px] font-medium shrink-0 transition-colors"
          style={{ color: "var(--text-muted)", border: "1px solid var(--border-subtle)" }}
          onMouseEnter={(e) => { e.currentTarget.style.color = "var(--blue)"; e.currentTarget.style.borderColor = "rgba(77,155,255,0.3)"; }}
          onMouseLeave={(e) => { e.currentTarget.style.color = "var(--text-muted)"; e.currentTarget.style.borderColor = "var(--border-subtle)"; }}
          title="Import from Postman or Insomnia (⌘⇧I)"
        >
          Import
        </button>

        <BranchIndicator transition={branchTransition} />
        <EnvironmentSelector onEnvironmentChange={setActiveEnv} />
      </header>

      {/* Branch switch banner */}
      {branchTransition?.active && (
        <div
          className="shrink-0 flex items-center justify-center gap-3 py-2 px-4"
          style={{
            background: "linear-gradient(90deg, rgba(187,128,255,0.08), rgba(77,155,255,0.08), rgba(187,128,255,0.08))",
            borderBottom: "1px solid rgba(187,128,255,0.2)",
            animation: "fadeIn 0.3s ease-out",
          }}
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="var(--purple)" strokeWidth="2" className="anim-spin" style={{ animationDuration: "1s" }}>
            <path d="M21 12a9 9 0 1 1-6.219-8.56"/>
          </svg>
          <span style={{ fontSize: "var(--fs-sm)", fontWeight: 500 }} style={{ color: "var(--purple)" }}>
            Context switching to <span className="font-mono font-bold">{branchTransition.to ?? "detached HEAD"}</span>
          </span>
        </div>
      )}

      {/* ═══ Tab Bar ═══ */}
      {tabs.length > 0 && (
        <div
          style={{
            display: "flex", alignItems: "stretch", flexShrink: 0,
            overflowX: "auto",
            background: "var(--bg-surface)",
            borderBottom: "1px solid var(--border-subtle)",
            height: 38,
            scrollbarWidth: "none",
          }}
        >
          {tabs.map((tab) => (
            <TabButton
              key={tab.id}
              tab={tab}
              isActive={tab.id === activeTabId}
              onClick={() => { setActiveTabId(tab.id); }}
              onClose={() => closeTab(tab.id)}
            />
          ))}
        </div>
      )}

      {/* ═══ Main ═══ */}
      <div className="flex-1 flex overflow-hidden">
        <CollectionSidebar
          entries={entries}
          selectedPath={selectedEntry?.path ?? null}
          onSelect={handleSelectEntry}
          onNewRequest={handleNewRequest}
          onNewGrpcRequest={handleNewGrpcRequest}
          width={sidebarWidth}
        />

        {/* Resize Handle */}
        <div
          className="resize-handle"
          onMouseDown={startResize}
        />

        {/* Content */}
        {selectedEntry?.entry_type === "environment" ? (
          <EnvironmentPanel
            environmentName={selectedEntry.name}
            allEnvironments={environments}
            onSaved={async () => { await refreshEntries(); toast.success("Environment saved"); }}
            onDeleted={async () => { setSelectedEntry(null); if (selectedEntry) closeTab(selectedEntry.id); await refreshEntries(); toast.info("Environment deleted"); }}
          />
        ) : selectedEntry?.entry_type === "grpc_request" ? (
          <GrpcPanel
            request={selectedGrpcRequest}
            requestPath={selectedEntry?.path ?? null}
            activeEnvironment={activeEnv}
            onSaved={handleSaved}
            onDeleted={handleDeleted}
          />
        ) : selectedEntry ? (
          <RequestPanel
            request={selectedRequest}
            requestPath={selectedEntry?.path ?? null}
            activeEnvironment={activeEnv}
            onSaved={handleSaved}
            onDeleted={handleDeleted}
          />
        ) : (
          <EmptyState />
        )}
      </div>

      {/* ═══ Status Bar ═══ */}
      <footer
        style={{
          display: "flex", alignItems: "center", gap: "var(--sp-4)",
          padding: "0 var(--sp-5)",
          height: 30, flexShrink: 0, userSelect: "none",
          background: "var(--bg-surface)",
          borderTop: "1px solid var(--border-subtle)",
          fontSize: "var(--fs-xs)", color: "var(--text-muted)",
        }}
      >
        {restCount > 0 && <span style={{ color: "var(--m-get)" }}>{restCount} REST</span>}
        {grpcCount > 0 && <span style={{ color: "var(--purple)" }}>{grpcCount} gRPC</span>}
        <span style={{ color: "var(--border-strong)" }}>·</span>
        <span style={{ color: activeEnv ? "var(--cyan)" : undefined }}>
          {activeEnv ?? "no env"}
        </span>
        <div style={{ flex: 1 }} />
        {tabs.length > 0 && (
          <span>{tabs.length} tab{tabs.length > 1 ? "s" : ""}</span>
        )}
        <span className="font-mono" style={{ fontSize: "var(--fs-2xs)", color: "var(--text-ghost)" }}>v0.1.0</span>
      </footer>

      {/* Import Dialog */}
      {showImport && (
        <ImportDialog
          onClose={() => setShowImport(false)}
          onImported={handleImportComplete}
        />
      )}
    </div>
  );
}

/* ═══════════════════════════════════════════════════════════════
 * Tab Button
 * ═══════════════════════════════════════════════════════════════ */

const TAB_METHOD_COLORS: Record<string, string> = {
  GET: "var(--m-get)", POST: "var(--m-post)", PUT: "var(--m-put)",
  PATCH: "var(--m-patch)", DELETE: "var(--m-delete)", HEAD: "var(--m-head)",
  OPTIONS: "var(--m-options)",
};

function TabButton({ tab, isActive, onClick, onClose }: {
  tab: Tab; isActive: boolean; onClick: () => void; onClose: () => void;
}) {
  const methodColor = tab.type === "grpc"
    ? "var(--purple)"
    : TAB_METHOD_COLORS[(tab.method ?? "GET").toUpperCase()] ?? "var(--blue)";

  return (
    <div
      onClick={onClick}
      style={{
        display: "flex", alignItems: "center", gap: "var(--sp-2)",
        padding: "0 var(--sp-4)", height: "100%",
        flexShrink: 0, cursor: "pointer",
        borderBottom: isActive ? `2px solid ${methodColor}` : "2px solid transparent",
        background: isActive ? "var(--bg-base)" : "transparent",
        borderRight: "1px solid var(--border-subtle)",
        maxWidth: 200,
        transition: "all var(--dur) var(--ease)",
      }}
      onMouseEnter={(e) => {
        if (!isActive) e.currentTarget.style.background = "var(--bg-hover)";
        const closeBtn = e.currentTarget.querySelector('[data-close]') as HTMLElement;
        if (closeBtn) closeBtn.style.opacity = "0.6";
      }}
      onMouseLeave={(e) => {
        if (!isActive) e.currentTarget.style.background = "transparent";
        const closeBtn = e.currentTarget.querySelector('[data-close]') as HTMLElement;
        if (closeBtn) closeBtn.style.opacity = "0";
      }}
    >
      <span style={{
        width: 7, height: 7, borderRadius: "var(--r-full)", flexShrink: 0,
        background: methodColor,
        boxShadow: isActive ? `0 0 6px color-mix(in srgb, ${methodColor} 40%, transparent)` : "none",
        transition: "box-shadow var(--dur)",
      }}/>
      <span style={{
        fontSize: "var(--fs-sm)",
        color: isActive ? "var(--text-primary)" : "var(--text-tertiary)",
        fontWeight: isActive ? 500 : 400,
        overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap",
        transition: "color var(--dur)",
      }}>
        {tab.name}
      </span>
      {tab.dirty && <span className="dot-unsaved" style={{ width: 5, height: 5 }} />}
      <button
        data-close
        onClick={(e) => { e.stopPropagation(); onClose(); }}
        style={{
          opacity: 0, flexShrink: 0, marginLeft: "auto",
          color: "var(--text-muted)", padding: "2px", borderRadius: "var(--r-xs)",
          transition: "all var(--dur)",
        }}
        onMouseEnter={(e) => {
          e.currentTarget.style.color = "var(--text-primary)";
          e.currentTarget.style.background = "var(--bg-hover)";
          e.currentTarget.style.opacity = "1";
        }}
        onMouseLeave={(e) => {
          e.currentTarget.style.color = "var(--text-muted)";
          e.currentTarget.style.background = "transparent";
        }}
      >
        <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="3"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
      </button>
    </div>
  );
}

/* ═══════════════════════════════════════════════════════════════
 * Empty State — shown when no request selected
 * ═══════════════════════════════════════════════════════════════ */

function EmptyState() {
  return (
    <div style={{
      flex: 1, display: "flex", flexDirection: "column",
      alignItems: "center", justifyContent: "center",
      gap: "var(--sp-8)", background: "var(--bg-base)",
    }}>
      <div className="anim-fade-in-up" style={{ textAlign: "center" }}>
        <div style={{
          width: 80, height: 80, borderRadius: "var(--r-2xl)",
          background: "var(--bg-surface)", border: "1px solid var(--border-subtle)",
          display: "flex", alignItems: "center", justifyContent: "center",
          margin: "0 auto var(--sp-6)",
        }}>
          <svg width={32} height={32} viewBox="0 0 24 24" fill="none" stroke="var(--text-muted)" strokeWidth={1} strokeLinecap="round" strokeLinejoin="round">
            <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>
          </svg>
        </div>
        <p style={{ fontSize: "var(--fs-xl)", fontWeight: 500, color: "var(--text-secondary)", marginBottom: "var(--sp-2)" }}>
          Select a request to get started
        </p>
        <p style={{ fontSize: "var(--fs-sm)", color: "var(--text-muted)", lineHeight: "var(--lh-relaxed)" }}>
          Choose from the sidebar or use the shortcuts below
        </p>
      </div>

      <div className="anim-fade-in" style={{
        display: "grid", gridTemplateColumns: "1fr 1fr", gap: "var(--sp-3) var(--sp-10)",
        padding: "var(--sp-5) var(--sp-8)",
        borderRadius: "var(--r-xl)",
        background: "var(--bg-surface)", border: "1px solid var(--border-subtle)",
        animationDelay: "150ms",
      }}>
        <ShortcutRow keys="⌘ S" label="Save request" />
        <ShortcutRow keys="⌘ ↵" label="Send request" />
        <ShortcutRow keys="⌘ F" label="Search sidebar" />
        <ShortcutRow keys="⌘ W" label="Close tab" />
        <ShortcutRow keys="⌘ ⇧ I" label="Import collection" />
        <ShortcutRow keys="Ctrl F" label="Quick search" />
      </div>
    </div>
  );
}

function ShortcutRow({ keys, label }: { keys: string; label: string }) {
  return (
    <div style={{ display: "flex", alignItems: "center", gap: "var(--sp-3)" }}>
      <span className="kbd">{keys}</span>
      <span style={{ fontSize: "var(--fs-sm)", color: "var(--text-muted)" }}>{label}</span>
    </div>
  );
}

/* ═══════════════════════════════════════════════════════════════
 * Welcome Screen
 * ═══════════════════════════════════════════════════════════════ */

type WelcomeView = "home" | "create";

function WelcomeScreen({ onOpened }: { onOpened: (info: CollectionInfo) => void }) {
  const [view, setView] = useState<WelcomeView>("home");
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [recent, setRecent] = useState<RecentCollection[]>(getRecentCollections());
  const [createPath, setCreatePath] = useState("");
  const [createName, setCreateName] = useState("");

  const handleOpenExisting = async () => {
    try {
      const selected = await open({ directory: true, multiple: false, title: "Open API Collection" });
      if (!selected) return;
      setLoading(true); setError(null);
      const info = await api.openCollection(selected);
      onOpened(info);
    } catch (e: any) {
      const msg = e.message ?? String(e);
      setError(msg.includes("not found") || msg.includes("NOT_FOUND")
        ? "No collection.jsonc found in this folder. Use 'Create New' to initialize one."
        : msg);
    } finally { setLoading(false); }
  };

  const handleOpenRecent = async (r: RecentCollection) => {
    setLoading(true); setError(null);
    try { onOpened(await api.openCollection(r.path)); }
    catch (e: any) {
      setError(`Failed to open "${r.name}": ${e.message ?? e}`);
      removeRecentCollection(r.path); setRecent(getRecentCollections());
    } finally { setLoading(false); }
  };

  const handleSelectCreatePath = async () => {
    try {
      const selected = await open({ directory: true, multiple: false, title: "Choose Folder for New Collection" });
      if (selected) {
        setCreatePath(selected);
        if (!createName.trim()) {
          const folderName = selected.replace(/\\/g, "/").replace(/\/$/, "").split("/").pop() ?? "";
          if (folderName) setCreateName(folderName);
        }
      }
    } catch {}
  };

  const handleCreate = async () => {
    if (!createPath.trim() || !createName.trim()) return;
    setLoading(true); setError(null);
    try { onOpened(await api.initCollection(createPath, createName)); }
    catch (e: any) { setError(e.message ?? String(e)); }
    finally { setLoading(false); }
  };

  const handleRemoveRecent = (path: string) => {
    removeRecentCollection(path); setRecent(getRecentCollections());
  };

  return (
    <div className="h-screen flex items-center justify-center" style={{ background: "var(--bg-base)" }}>
      <div className="anim-fade-in" style={{ width: 520 }}>

        {/* Logo */}
        <div className="flex items-center gap-3 mb-8">
          <div className="w-11 h-11 rounded-xl flex items-center justify-center" style={{ background: "rgba(77,155,255,0.12)" }}>
            <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="var(--blue)" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>
            </svg>
          </div>
          <div>
            <h1 className="text-2xl font-bold" style={{ color: "var(--text-primary)" }}>API Client</h1>
            <p className="text-xs" style={{ color: "var(--text-tertiary)" }}>Git-native · Multi-protocol · Encrypted secrets</p>
          </div>
        </div>

        {view === "home" && (
          <>
            <div className="grid grid-cols-2 gap-3 mb-6">
              <ActionCard icon={<FolderOpenIcon />} title="Open Collection" desc="Open an existing collection folder" onClick={handleOpenExisting} disabled={loading} />
              <ActionCard icon={<PlusCircleIcon />} title="Create New" desc="Initialize a new API collection" onClick={() => { setView("create"); setError(null); }} accent disabled={loading} />
            </div>

            {recent.length > 0 && (
              <div>
                <div className="text-[10px] font-semibold uppercase tracking-wider mb-2 px-1" style={{ color: "var(--text-tertiary)" }}>Recent Collections</div>
                <div className="space-y-1">
                  {recent.map((r) => (
                    <div
                      key={r.path}
                      className="flex items-center gap-3 px-3 py-2.5 rounded-lg cursor-pointer transition-colors group"
                      style={{ background: "var(--bg-surface)", border: "1px solid var(--border-subtle)" }}
                      onClick={() => handleOpenRecent(r)}
                      onMouseEnter={(e) => { e.currentTarget.style.background = "var(--bg-raised)"; e.currentTarget.style.borderColor = "var(--border-default)"; }}
                      onMouseLeave={(e) => { e.currentTarget.style.background = "var(--bg-surface)"; e.currentTarget.style.borderColor = "var(--border-subtle)"; }}
                    >
                      <div className="w-8 h-8 rounded-md flex items-center justify-center shrink-0" style={{ background: "rgba(77,155,255,0.08)" }}>
                        <Zap />
                      </div>
                      <div className="flex-1 min-w-0">
                        <div className="text-sm font-medium truncate" style={{ color: "var(--text-primary)" }}>{r.name}</div>
                        <div className="text-[10px] font-mono truncate" style={{ color: "var(--text-muted)" }}>{r.path}</div>
                      </div>
                      <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>{formatRelativeTime(r.openedAt)}</div>
                      <button
                        onClick={(e) => { e.stopPropagation(); handleRemoveRecent(r.path); }}
                        className="opacity-0 group-hover:opacity-50 hover:!opacity-100 transition-opacity shrink-0"
                        style={{ color: "var(--text-muted)" }}
                      >
                        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </>
        )}

        {view === "create" && (
          <div className="rounded-lg p-5" style={{ background: "var(--bg-surface)", border: "1px solid var(--border-default)" }}>
            <div className="flex items-center gap-2 mb-4">
              <button
                onClick={() => { setView("home"); setError(null); }}
                className="w-6 h-6 flex items-center justify-center rounded-md transition-colors"
                style={{ color: "var(--text-muted)" }}
                onMouseEnter={(e) => { e.currentTarget.style.color = "var(--text-primary)"; }}
                onMouseLeave={(e) => { e.currentTarget.style.color = "var(--text-muted)"; }}
              >
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"><path d="M19 12H5"/><path d="M12 19l-7-7 7-7"/></svg>
              </button>
              <h2 className="text-sm font-semibold" style={{ color: "var(--text-primary)" }}>Create New Collection</h2>
            </div>

            <label className="block text-[11px] font-medium mb-1.5" style={{ color: "var(--text-secondary)" }}>1. Choose folder</label>
            <div className="flex gap-2 mb-4">
              <div onClick={handleSelectCreatePath} className="flex-1 px-3 py-2.5 rounded-md text-sm cursor-pointer truncate transition-colors"
                style={{ background: "var(--bg-raised)", border: `1px solid ${createPath ? "var(--green)" : "var(--border-default)"}`, color: createPath ? "var(--text-primary)" : "var(--text-muted)" }}>
                {createPath || "Click to select a folder..."}
              </div>
              <button onClick={handleSelectCreatePath} className="px-4 py-2.5 rounded-md text-xs font-medium shrink-0 transition-colors"
                style={{ background: createPath ? "var(--bg-raised)" : "var(--blue)", border: "1px solid var(--border-default)", color: createPath ? "var(--text-secondary)" : "#fff" }}>
                {createPath ? "Change" : "Browse"}
              </button>
            </div>

            <label className="block text-[11px] font-medium mb-1.5" style={{ color: "var(--text-secondary)" }}>2. Collection name</label>
            <input type="text" value={createName} onChange={(e) => setCreateName(e.target.value)} placeholder="my-api-collection"
              className="w-full px-3 py-2 rounded-md text-sm outline-none mb-5"
              style={{ background: "var(--bg-raised)", border: `1px solid ${createName.trim() ? "var(--green)" : "var(--border-default)"}`, color: "var(--text-primary)" }}
            />

            <button onClick={handleCreate} disabled={loading || !createName.trim() || !createPath.trim()}
              className="w-full px-4 py-2.5 rounded-md text-sm font-semibold transition-all"
              style={{ background: (createName.trim() && createPath.trim()) ? "var(--blue)" : "var(--bg-raised)", color: (createName.trim() && createPath.trim()) ? "#fff" : "var(--text-muted)", opacity: loading ? 0.7 : 1 }}>
              {loading ? "Creating..." : "Create Collection"}
            </button>

            {(!createName.trim() || !createPath.trim()) && (
              <p style={{ fontSize: "var(--fs-2xs)", marginTop: "var(--sp-2)", textAlign: "center" }} style={{ color: "var(--amber)" }}>
                {!createPath.trim() ? "Select a folder to continue" : "Enter a collection name to continue"}
              </p>
            )}
          </div>
        )}

        {error && (
          <div className="anim-fade-in"
            style={{ marginTop: "var(--sp-4)", borderRadius: "var(--r-lg)", padding: "var(--sp-3) var(--sp-4)", fontSize: "var(--fs-sm)" }}
            style={{ background: "rgba(244,88,102,0.08)", border: "1px solid rgba(244,88,102,0.2)", color: "var(--red)" }}>
            {error}
          </div>
        )}
        {loading && (
          <div className="mt-3 flex items-center justify-center gap-2 text-xs" style={{ color: "var(--text-muted)" }}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" className="anim-spin"><path d="M21 12a9 9 0 1 1-6.219-8.56"/></svg>
            Loading...
          </div>
        )}
      </div>
    </div>
  );
}

/* ─── Welcome Screen Sub-components ─── */

function ActionCard({ icon, title, desc, onClick, accent, disabled }: {
  icon: React.ReactNode; title: string; desc: string; onClick: () => void; accent?: boolean; disabled?: boolean;
}) {
  return (
    <button onClick={onClick} disabled={disabled}
      className="flex flex-col items-start gap-2 p-4 rounded-lg text-left transition-all"
      style={{
        background: accent ? "rgba(77,155,255,0.06)" : "var(--bg-surface)",
        border: `1px solid ${accent ? "rgba(77,155,255,0.2)" : "var(--border-default)"}`,
        opacity: disabled ? 0.6 : 1, cursor: disabled ? "not-allowed" : "pointer",
      }}
      onMouseEnter={(e) => { if (!disabled) { e.currentTarget.style.background = accent ? "rgba(77,155,255,0.1)" : "var(--bg-raised)"; } }}
      onMouseLeave={(e) => { e.currentTarget.style.background = accent ? "rgba(77,155,255,0.06)" : "var(--bg-surface)"; }}
    >
      <span style={{ color: accent ? "var(--blue)" : "var(--text-secondary)" }}>{icon}</span>
      <div>
        <div className="text-sm font-semibold" style={{ color: "var(--text-primary)" }}>{title}</div>
        <div className="text-[11px] mt-0.5" style={{ color: "var(--text-muted)" }}>{desc}</div>
      </div>
    </button>
  );
}

function FolderOpenIcon() {
  return <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round"><path d="M5 19a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4l2 3h7a2 2 0 0 1 2 2v1"/><path d="M21 15H7l-2 4h16l-2-4z"/></svg>;
}
function PlusCircleIcon() {
  return <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round"><circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="16"/><line x1="8" y1="12" x2="16" y2="12"/></svg>;
}

function formatRelativeTime(timestamp: number): string {
  const diff = Date.now() - timestamp;
  const mins = Math.floor(diff / 60000);
  if (mins < 1) return "just now";
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days}d ago`;
  return new Date(timestamp).toLocaleDateString();
}
