import { useState, useMemo, useRef, useEffect } from "react";
import type { CollectionEntry } from "../lib/types";

/* ─── Method config ─── */
const MCFG: Record<string, { label: string; color: string }> = {
  GET:     { label: "GET",  color: "var(--m-get)" },
  POST:    { label: "POST", color: "var(--m-post)" },
  PUT:     { label: "PUT",  color: "var(--m-put)" },
  PATCH:   { label: "PTCH", color: "var(--m-patch)" },
  DELETE:  { label: "DEL",  color: "var(--m-delete)" },
  HEAD:    { label: "HEAD", color: "var(--m-head)" },
  OPTIONS: { label: "OPT",  color: "var(--m-options)" },
};

interface Props {
  entries: CollectionEntry[];
  selectedPath: string | null;
  onSelect: (entry: CollectionEntry) => void;
  onNewRequest?: (folder: string) => void;
  onNewGrpcRequest?: (folder: string) => void;
  width: number;
}

export function CollectionSidebar({ entries, selectedPath, onSelect, onNewRequest, onNewGrpcRequest, width }: Props) {
  const [search, setSearch] = useState("");
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [showMenu, setShowMenu] = useState(false);
  const [searchFocused, setSearchFocused] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  const filtered = useMemo(() => {
    if (!search.trim()) return entries;
    const q = search.toLowerCase();
    return entries.filter(e =>
      e.name.toLowerCase().includes(q) || e.path.toLowerCase().includes(q) || (e.method ?? "").toLowerCase().includes(q)
    );
  }, [entries, search]);

  const tree = useMemo(() => buildTree(filtered), [filtered]);

  const toggle = (path: string) => {
    setCollapsed(prev => { const n = new Set(prev); n.has(path) ? n.delete(path) : n.add(path); return n; });
  };

  useEffect(() => {
    if (!showMenu) return;
    const h = (e: MouseEvent) => { if (menuRef.current && !menuRef.current.contains(e.target as Node)) setShowMenu(false); };
    document.addEventListener("mousedown", h);
    return () => document.removeEventListener("mousedown", h);
  }, [showMenu]);

  useEffect(() => {
    const h = (e: KeyboardEvent) => { if (e.key === "f" && (e.metaKey || e.ctrlKey)) { e.preventDefault(); searchRef.current?.focus(); } };
    document.addEventListener("keydown", h);
    return () => document.removeEventListener("keydown", h);
  }, []);

  return (
    <div style={{
      width, minWidth: 220, maxWidth: 420,
      background: "var(--bg-inset)",
      borderRight: "1px solid var(--border-subtle)",
      display: "flex", flexDirection: "column", flexShrink: 0, overflow: "hidden",
    }}>

      {/* ─── Header ─── */}
      <div style={{ padding: "var(--sp-4) var(--sp-3) var(--sp-3)", borderBottom: "1px solid var(--border-subtle)" }}>
        <div style={{ display: "flex", alignItems: "center", gap: "var(--sp-2)" }}>
          {/* Search */}
          <div style={{
            flex: 1, display: "flex", alignItems: "center", gap: "var(--sp-2)",
            padding: "var(--sp-2) var(--sp-3)",
            background: searchFocused ? "var(--bg-base)" : "var(--bg-surface)",
            border: `1.5px solid ${searchFocused ? "var(--border-focus)" : "var(--border-subtle)"}`,
            borderRadius: "var(--r-md)",
            boxShadow: searchFocused ? "0 0 0 3px rgba(91,160,255,0.08)" : "none",
            transition: "all var(--dur-normal) var(--ease)",
          }}>
            <svg width={14} height={14} viewBox="0 0 24 24" fill="none" stroke={searchFocused ? "var(--blue)" : "var(--text-muted)"} strokeWidth={2} style={{ flexShrink: 0, transition: "stroke var(--dur)" }}>
              <circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/>
            </svg>
            <input
              ref={searchRef}
              type="text" value={search}
              onChange={e => setSearch(e.target.value)}
              onFocus={() => setSearchFocused(true)}
              onBlur={() => setSearchFocused(false)}
              placeholder="Search requests…"
              style={{
                flex: 1, background: "transparent", border: "none", outline: "none",
                color: "var(--text-primary)", fontSize: "var(--fs-sm)",
              }}
            />
            {search && (
              <button onClick={() => setSearch("")} style={{
                color: "var(--text-muted)", padding: "2px",
                borderRadius: "var(--r-xs)", transition: "all var(--dur)",
              }}
                onMouseEnter={e => { e.currentTarget.style.color = "var(--text-secondary)"; e.currentTarget.style.background = "var(--bg-hover)"; }}
                onMouseLeave={e => { e.currentTarget.style.color = "var(--text-muted)"; e.currentTarget.style.background = "transparent"; }}
              >
                <svg width={12} height={12} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={3}><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
              </button>
            )}
          </div>

          {/* New button */}
          {(onNewRequest || onNewGrpcRequest) && (
            <div ref={menuRef} style={{ position: "relative" }}>
              <button
                onClick={() => setShowMenu(p => !p)}
                title="New request"
                style={{
                  width: 34, height: 34, display: "flex", alignItems: "center", justifyContent: "center",
                  borderRadius: "var(--r-md)",
                  background: showMenu ? "var(--blue)" : "var(--bg-surface)",
                  border: `1.5px solid ${showMenu ? "var(--blue)" : "var(--border-subtle)"}`,
                  color: showMenu ? "#fff" : "var(--text-tertiary)",
                  boxShadow: showMenu ? "var(--shadow-glow-blue)" : "none",
                  transition: "all var(--dur)",
                }}
              >
                <svg width={15} height={15} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.5} strokeLinecap="round">
                  <line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/>
                </svg>
              </button>
              {showMenu && (
                <div className="anim-slide-dn glass dropdown" style={{
                  position: "absolute", right: 0, top: "calc(100% + 8px)", zIndex: 50,
                  minWidth: 200, padding: "var(--sp-2)",
                }}>
                  {onNewRequest && <MenuItem label="New REST Request" badge="GET" color="var(--m-get)" onClick={() => { onNewRequest(""); setShowMenu(false); }} />}
                  {onNewGrpcRequest && <MenuItem label="New gRPC Request" badge="gRPC" color="var(--purple)" onClick={() => { onNewGrpcRequest(""); setShowMenu(false); }} />}
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      {/* ─── Tree ─── */}
      <div ref={scrollRef} style={{ flex: 1, overflow: "auto", padding: "var(--sp-2) 0" }}>
        {tree.length === 0 ? (
          <div style={{ padding: "var(--sp-16) var(--sp-6)", textAlign: "center" }}>
            {search ? (
              <div className="anim-fade-in">
                <svg width={32} height={32} viewBox="0 0 24 24" fill="none" stroke="var(--text-muted)" strokeWidth={1.5} style={{ margin: "0 auto var(--sp-4)", opacity: 0.4 }}>
                  <circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/>
                </svg>
                <p style={{ fontSize: "var(--fs-sm)", color: "var(--text-tertiary)", marginBottom: "var(--sp-1)" }}>
                  No results for "<strong style={{ color: "var(--text-secondary)" }}>{search}</strong>"
                </p>
                <button onClick={() => setSearch("")} style={{
                  fontSize: "var(--fs-xs)", color: "var(--blue)", padding: "var(--sp-1) var(--sp-3)",
                  borderRadius: "var(--r-sm)", marginTop: "var(--sp-2)",
                }}
                  onMouseEnter={e => { e.currentTarget.style.background = "var(--bg-selected)"; }}
                  onMouseLeave={e => { e.currentTarget.style.background = "transparent"; }}
                >Clear search</button>
              </div>
            ) : (
              <div className="anim-fade-in">
                <div style={{
                  width: 56, height: 56, borderRadius: "var(--r-xl)",
                  background: "var(--bg-surface)", border: "1px solid var(--border-subtle)",
                  display: "flex", alignItems: "center", justifyContent: "center",
                  margin: "0 auto var(--sp-5)",
                }}>
                  <svg width={24} height={24} viewBox="0 0 24 24" fill="none" stroke="var(--text-muted)" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round">
                    <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>
                  </svg>
                </div>
                <p style={{ fontSize: "var(--fs-sm)", fontWeight: 500, color: "var(--text-tertiary)", marginBottom: "var(--sp-1)" }}>No requests yet</p>
                <p style={{ fontSize: "var(--fs-xs)", color: "var(--text-muted)", lineHeight: "var(--lh-relaxed)" }}>
                  Click <strong>+</strong> to create your first request<br/>or import from Postman / Insomnia
                </p>
              </div>
            )}
          </div>
        ) : (
          tree.map((node, i) => (
            <TreeNode key={node.path} node={node} selectedPath={selectedPath} onSelect={onSelect} collapsed={collapsed} onToggle={toggle} depth={0} />
          ))
        )}
      </div>
    </div>
  );
}

/* ─── Menu Item ─── */
function MenuItem({ label, badge, color, onClick }: { label: string; badge: string; color: string; onClick: () => void }) {
  return (
    <button
      onClick={onClick}
      style={{
        width: "100%", textAlign: "left",
        display: "flex", alignItems: "center", gap: "var(--sp-3)",
        padding: "var(--sp-2) var(--sp-3)",
        fontSize: "var(--fs-sm)", color: "var(--text-secondary)",
        borderRadius: "var(--r-sm)", transition: "all var(--dur)",
      }}
      onMouseEnter={e => { e.currentTarget.style.background = "var(--bg-hover)"; e.currentTarget.style.color = "var(--text-primary)"; }}
      onMouseLeave={e => { e.currentTarget.style.background = "transparent"; e.currentTarget.style.color = "var(--text-secondary)"; }}
    >
      <span className="badge" style={{ color, background: `color-mix(in srgb, ${color} 12%, transparent)` }}>{badge}</span>
      {label}
    </button>
  );
}

/* ─── Tree ─── */
interface TNode { name: string; path: string; entry?: CollectionEntry; children: TNode[]; }

function TreeNode({ node, selectedPath, onSelect, collapsed, onToggle, depth }: {
  node: TNode; selectedPath: string | null; onSelect: (e: CollectionEntry) => void;
  collapsed: Set<string>; onToggle: (p: string) => void; depth: number;
}) {
  const isFolder = node.children.length > 0 && !node.entry;
  const isClosed = collapsed.has(node.path);
  const isActive = node.entry?.path === selectedPath;
  const indent = depth * 16 + 14;

  if (isFolder) {
    const count = countLeaves(node);
    return (
      <div>
        <button
          onClick={() => onToggle(node.path)}
          style={{
            width: "100%", display: "flex", alignItems: "center", gap: "var(--sp-2)",
            paddingLeft: indent, paddingRight: "var(--sp-3)", height: 34,
            color: "var(--text-secondary)", borderRadius: 0,
            transition: "all var(--dur)",
          }}
          onMouseEnter={e => { e.currentTarget.style.background = "var(--bg-hover)"; }}
          onMouseLeave={e => { e.currentTarget.style.background = "transparent"; }}
        >
          <svg width={10} height={10} viewBox="0 0 24 24" fill="none" stroke="var(--text-muted)" strokeWidth={2.5}
            style={{ transform: isClosed ? "rotate(-90deg)" : "rotate(0)", transition: "transform var(--dur-normal) var(--ease)" }}>
            <path d="M6 9l6 6 6-6"/>
          </svg>
          <svg width={14} height={14} viewBox="0 0 24 24" fill="none" stroke="var(--amber)" strokeWidth={1.5} opacity={0.5}>
            {isClosed
              ? <path d="M22 19a2 2 0 01-2 2H4a2 2 0 01-2-2V5a2 2 0 012-2h5l2 3h9a2 2 0 012 2z"/>
              : <><path d="M5 19a2 2 0 01-2-2V5a2 2 0 012-2h4l2 3h7a2 2 0 012 2v1"/><path d="M21 15H7l-2 4h16l-2-4z"/></>
            }
          </svg>
          <span style={{
            fontSize: "var(--fs-sm)", fontWeight: 500,
            flex: 1, textAlign: "left",
            overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap",
          }}>
            {node.name}
          </span>
          <span style={{
            fontSize: "var(--fs-2xs)", fontFamily: "var(--font-mono)",
            color: "var(--text-muted)",
            padding: "1px 5px", borderRadius: "var(--r-full)",
            background: "var(--bg-surface)",
          }}>{count}</span>
        </button>
        {!isClosed && (
          <div style={{ overflow: "hidden" }}>
            {node.children.map(c => (
              <TreeNode key={c.path} node={c} selectedPath={selectedPath} onSelect={onSelect} collapsed={collapsed} onToggle={onToggle} depth={depth + 1} />
            ))}
          </div>
        )}
      </div>
    );
  }

  if (!node.entry) return null;

  return (
    <button
      onClick={() => onSelect(node.entry!)}
      style={{
        width: "100%", display: "flex", alignItems: "center", gap: "var(--sp-2)",
        paddingLeft: indent + 14, paddingRight: "var(--sp-3)", height: 34,
        background: isActive
          ? "linear-gradient(90deg, rgba(91,160,255,0.10) 0%, rgba(91,160,255,0.03) 100%)"
          : "transparent",
        borderLeft: isActive ? "2px solid var(--blue)" : "2px solid transparent",
        borderRadius: 0,
        transition: "all var(--dur)",
      }}
      onMouseEnter={e => {
        if (!isActive) {
          e.currentTarget.style.background = "var(--bg-hover)";
          e.currentTarget.style.borderLeftColor = "rgba(91,160,255,0.2)";
        }
      }}
      onMouseLeave={e => {
        if (!isActive) {
          e.currentTarget.style.background = "transparent";
          e.currentTarget.style.borderLeftColor = "transparent";
        }
      }}
    >
      <EntryBadge entry={node.entry} />
      <span style={{
        fontSize: "var(--fs-sm)",
        color: isActive ? "var(--text-primary)" : "var(--text-secondary)",
        fontWeight: isActive ? 500 : 400,
        overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", textAlign: "left",
        transition: "color var(--dur)",
      }}>
        {node.entry.name}
      </span>
    </button>
  );
}

function EntryBadge({ entry }: { entry: CollectionEntry }) {
  if (entry.entry_type === "environment") return <span className="badge" style={{ color: "var(--amber)", background: "rgba(251,191,36,0.1)" }}>ENV</span>;
  if (entry.entry_type === "policy") return <span className="badge" style={{ color: "var(--red)", background: "rgba(248,113,113,0.1)" }}>POL</span>;
  if (entry.entry_type === "grpc_request") return <span className="badge" style={{ color: "var(--purple)", background: "rgba(167,139,250,0.1)" }}>gRPC</span>;
  const m = (entry.method ?? "GET").toUpperCase();
  const cfg = MCFG[m] ?? MCFG.GET;
  return <span className="badge" style={{ color: cfg.color, background: `color-mix(in srgb, ${cfg.color} 10%, transparent)` }}>{cfg.label}</span>;
}

function countLeaves(n: TNode): number { return n.children.reduce((a, c) => a + (c.entry ? 1 : countLeaves(c)), 0); }

function buildTree(entries: CollectionEntry[]): TNode[] {
  const root: TNode[] = [];
  const dirs = new Map<string, TNode>();
  for (const e of entries) {
    if (e.entry_type === ("folder" as any)) continue;
    const parts = e.path.replace(/\\/g, "/").split("/"); parts.pop();
    let parent = root; let cp = "";
    for (const p of parts) {
      cp += (cp ? "/" : "") + p;
      if (!dirs.has(cp)) { const n: TNode = { name: p, path: cp, children: [] }; dirs.set(cp, n); parent.push(n); }
      parent = dirs.get(cp)!.children;
    }
    parent.push({ name: e.name, path: e.path, entry: e, children: [] });
  }
  return root;
}
