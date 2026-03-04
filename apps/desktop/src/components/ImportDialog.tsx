import { useState, useCallback } from "react";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import * as api from "../lib/api";
import { Check, X, AlertTriangle, Loader } from "./Icons";

interface Props {
  onClose: () => void;
  onImported: () => void;
}

type Step = "pick" | "detect" | "confirm" | "importing" | "done";

export function ImportDialog({ onClose, onImported }: Props) {
  const [step, setStep] = useState<Step>("pick");
  const [filePath, setFilePath] = useState<string | null>(null);
  const [fileName, setFileName] = useState("");
  const [detectResult, setDetectResult] = useState<api.DetectResult | null>(null);
  const [importResult, setImportResult] = useState<api.ImportResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showWarnings, setShowWarnings] = useState(false);

  /* ─── Pick file ─── */
  const handlePickFile = async () => {
    try {
      const selected = await openFileDialog({
        title: "Import Collection",
        filters: [
          { name: "API Collections", extensions: ["json", "yaml", "yml"] },
          { name: "All Files", extensions: ["*"] },
        ],
        multiple: false,
      });

      if (!selected) return;
      const path = typeof selected === "string" ? selected : selected;
      setFilePath(path);
      setFileName(path.split("/").pop()?.split("\\").pop() ?? path);

      // Auto-detect
      setStep("detect");
      setError(null);
      try {
        const result = await api.detectImportFormat(path);
        setDetectResult(result);
        if (result.format === "unknown") {
          setError("Unrecognized format. Supported: Postman v2.1, Insomnia v4");
          setStep("pick");
        } else {
          setStep("confirm");
        }
      } catch (e: any) {
        setError(e?.message ?? String(e));
        setStep("pick");
      }
    } catch (e: any) {
      setError(e?.message ?? String(e));
    }
  };

  /* ─── Import ─── */
  const handleImport = async () => {
    if (!filePath) return;
    setStep("importing");
    setError(null);
    try {
      const result = await api.importCollection(filePath);
      setImportResult(result);
      setStep("done");
    } catch (e: any) {
      setError(e?.message ?? String(e));
      setStep("confirm");
    }
  };

  /* ─── Done → refresh ─── */
  const handleDone = () => {
    onImported();
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center"
      style={{ background: "rgba(0,0,0,0.6)", backdropFilter: "blur(4px)" }}
      onClick={(e) => { if (e.target === e.currentTarget && step !== "importing") onClose(); }}
    >
      <div
        className="rounded-xl shadow-2xl w-[480px] max-h-[85vh] overflow-hidden flex flex-col"
        style={{ background: "var(--bg-raised)", border: "1px solid var(--border-default)" }}
      >
        {/* ─── Header ─── */}
        <div className="flex items-center justify-between px-5 py-4" style={{ borderBottom: "1px solid var(--border-subtle)" }}>
          <div>
            <h2 className="text-sm font-bold" style={{ color: "var(--text-primary)" }}>
              {step === "done" ? "Import Complete" : "Import Collection"}
            </h2>
            <p className="text-[11px] mt-0.5" style={{ color: "var(--text-muted)" }}>
              Postman v2.1 &amp; Insomnia v4 supported
            </p>
          </div>
          {step !== "importing" && (
            <button
              onClick={onClose}
              className="w-7 h-7 flex items-center justify-center rounded-md transition-colors"
              style={{ color: "var(--text-muted)" }}
              onMouseEnter={(e) => { e.currentTarget.style.color = "var(--text-primary)"; }}
              onMouseLeave={(e) => { e.currentTarget.style.color = "var(--text-muted)"; }}
            >
              <X />
            </button>
          )}
        </div>

        {/* ─── Content ─── */}
        <div className="flex-1 overflow-auto px-5 py-4">

          {/* Step: Pick File */}
          {(step === "pick" || step === "detect") && (
            <div className="space-y-4">
              <button
                onClick={handlePickFile}
                disabled={step === "detect"}
                className="w-full py-8 rounded-lg text-center transition-all group"
                style={{
                  border: "2px dashed var(--border-default)",
                  background: "var(--bg-surface)",
                  color: "var(--text-secondary)",
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.borderColor = "var(--blue)";
                  e.currentTarget.style.background = "rgba(77,155,255,0.04)";
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.borderColor = "var(--border-default)";
                  e.currentTarget.style.background = "var(--bg-surface)";
                }}
              >
                {step === "detect" ? (
                  <div className="flex items-center justify-center gap-2">
                    <Loader />
                    <span className="text-xs">Detecting format...</span>
                  </div>
                ) : (
                  <>
                    <div className="text-2xl mb-2 opacity-40">📁</div>
                    <p className="text-xs font-medium">Click to select a file</p>
                    <p className="text-[10px] mt-1" style={{ color: "var(--text-muted)" }}>
                      .json (Postman) or .json/.yaml (Insomnia)
                    </p>
                  </>
                )}
              </button>

              {/* Format hints */}
              <div className="grid grid-cols-2 gap-2">
                <FormatHint
                  logo="🟠"
                  name="Postman"
                  description="Export from: Collections → ... → Export → v2.1"
                />
                <FormatHint
                  logo="🟣"
                  name="Insomnia"
                  description="Export from: ≡ → Import/Export → Export Data"
                />
              </div>
            </div>
          )}

          {/* Step: Confirm */}
          {step === "confirm" && detectResult && (
            <div className="space-y-4">
              {/* File info */}
              <div
                className="flex items-center gap-3 p-3 rounded-lg"
                style={{ background: "var(--bg-surface)", border: "1px solid var(--border-subtle)" }}
              >
                <span className="text-lg">{detectResult.format === "postman_v21" ? "🟠" : "🟣"}</span>
                <div className="flex-1 min-w-0">
                  <p className="text-xs font-semibold truncate" style={{ color: "var(--text-primary)" }}>{fileName}</p>
                  <p className="text-[10px]" style={{ color: "var(--blue)" }}>{detectResult.formatLabel}</p>
                </div>
                <button
                  onClick={() => { setStep("pick"); setDetectResult(null); setFilePath(null); }}
                  className="text-[10px] px-2 py-1 rounded"
                  style={{ color: "var(--text-muted)" }}
                >
                  Change
                </button>
              </div>

              {/* What will happen */}
              <div className="text-xs space-y-2" style={{ color: "var(--text-secondary)" }}>
                <p>This will import requests and environments into your current collection:</p>
                <ul className="space-y-1 pl-4">
                  <li>Requests → <span className="font-mono" style={{ color: "var(--cyan)" }}>requests/</span></li>
                  <li>Environments → <span className="font-mono" style={{ color: "var(--cyan)" }}>environments/</span></li>
                  <li>Variables → <span className="font-mono" style={{ color: "var(--cyan)" }}>{"{{variable}}"}</span> syntax (compatible)</li>
                </ul>
                <p style={{ color: "var(--text-muted)" }}>
                  Existing files won't be overwritten — new files are created alongside them.
                </p>
              </div>
            </div>
          )}

          {/* Step: Importing */}
          {step === "importing" && (
            <div className="flex flex-col items-center justify-center py-12 gap-3">
              <div className="animate-spin">
                <Loader />
              </div>
              <p className="text-xs" style={{ color: "var(--text-secondary)" }}>
                Importing collection...
              </p>
              <p className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                Parsing, converting, and writing files
              </p>
            </div>
          )}

          {/* Step: Done */}
          {step === "done" && importResult && (
            <div className="space-y-4">
              {/* Success banner */}
              <div
                className="flex items-center gap-3 p-3 rounded-lg"
                style={{ background: "rgba(61,214,140,0.08)", border: "1px solid rgba(61,214,140,0.2)" }}
              >
                <div className="w-8 h-8 rounded-full flex items-center justify-center" style={{ background: "rgba(61,214,140,0.15)" }}>
                  <Check />
                </div>
                <div>
                  <p className="text-xs font-semibold" style={{ color: "var(--green)" }}>
                    Successfully imported "{importResult.name}"
                  </p>
                  <p className="text-[10px]" style={{ color: "var(--text-muted)" }}>from {importResult.format}</p>
                </div>
              </div>

              {/* Stats */}
              <div className="grid grid-cols-3 gap-3">
                <StatCard label="Requests" value={importResult.totalRequests} color="var(--blue)" />
                <StatCard label="Folders" value={importResult.totalFolders} color="var(--cyan)" />
                <StatCard label="Environments" value={importResult.totalEnvironments} color="var(--green)" />
              </div>

              {importResult.skipped > 0 && (
                <div className="text-[11px] flex items-center gap-1" style={{ color: "var(--amber)" }}>
                  <AlertTriangle /> {importResult.skipped} items skipped
                </div>
              )}

              {/* Warnings */}
              {importResult.warnings.length > 0 && (
                <div>
                  <button
                    onClick={() => setShowWarnings((p) => !p)}
                    className="text-[11px] flex items-center gap-1 transition-colors"
                    style={{ color: "var(--text-muted)" }}
                  >
                    <span>{showWarnings ? "▾" : "▸"}</span>
                    {importResult.warnings.length} warnings
                  </button>
                  {showWarnings && (
                    <div
                      className="mt-2 max-h-40 overflow-auto rounded-md p-2 space-y-1"
                      style={{ background: "var(--bg-surface)", border: "1px solid var(--border-subtle)" }}
                    >
                      {importResult.warnings.map((w, i) => (
                        <p key={i} className="text-[10px] font-mono" style={{ color: "var(--text-muted)" }}>
                          • {w}
                        </p>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
          )}

          {/* Error */}
          {error && (
            <div
              className="mt-3 px-3 py-2.5 rounded-md text-xs flex items-start gap-2"
              style={{ background: "rgba(244,88,102,0.08)", border: "1px solid rgba(244,88,102,0.2)", color: "var(--red)" }}
            >
              <AlertTriangle />
              <pre className="whitespace-pre-wrap text-[10px] font-mono">{error}</pre>
            </div>
          )}
        </div>

        {/* ─── Footer ─── */}
        <div className="flex items-center justify-end gap-2 px-5 py-3" style={{ borderTop: "1px solid var(--border-subtle)" }}>
          {step === "confirm" && (
            <>
              <button
                onClick={onClose}
                className="px-4 py-1.5 rounded-md text-xs"
                style={{ color: "var(--text-secondary)" }}
              >
                Cancel
              </button>
              <button
                onClick={handleImport}
                className="flex items-center gap-1.5 px-4 py-1.5 rounded-md text-xs font-semibold transition-all"
                style={{
                  background: "rgba(77,155,255,0.12)",
                  border: "1px solid rgba(77,155,255,0.3)",
                  color: "var(--blue)",
                }}
              >
                Import
              </button>
            </>
          )}
          {step === "done" && (
            <button
              onClick={handleDone}
              className="flex items-center gap-1.5 px-4 py-1.5 rounded-md text-xs font-semibold"
              style={{
                background: "rgba(61,214,140,0.12)",
                border: "1px solid rgba(61,214,140,0.3)",
                color: "var(--green)",
              }}
            >
              <Check /> Done
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

/* ─── Sub-components ─── */

function FormatHint({ logo, name, description }: { logo: string; name: string; description: string }) {
  return (
    <div
      className="p-2.5 rounded-md"
      style={{ background: "var(--bg-surface)", border: "1px solid var(--border-subtle)" }}
    >
      <div className="flex items-center gap-1.5 mb-1">
        <span className="text-sm">{logo}</span>
        <span className="text-[11px] font-semibold" style={{ color: "var(--text-primary)" }}>{name}</span>
      </div>
      <p className="text-[9px] leading-relaxed" style={{ color: "var(--text-muted)" }}>{description}</p>
    </div>
  );
}

function StatCard({ label, value, color }: { label: string; value: number; color: string }) {
  return (
    <div
      className="text-center p-3 rounded-lg"
      style={{ background: "var(--bg-surface)", border: "1px solid var(--border-subtle)" }}
    >
      <div className="text-lg font-bold font-mono" style={{ color }}>{value}</div>
      <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>{label}</div>
    </div>
  );
}
