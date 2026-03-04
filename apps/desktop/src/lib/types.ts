/**
 * TypeScript types matching the Rust IPC response structs.
 *
 * These MUST stay in sync with the Rust `#[derive(Serialize)]` types in
 * `apps/desktop/src-tauri/src/commands/`. Any mismatch is a bug.
 *
 * Naming convention: camelCase (serde(rename_all = "camelCase") on Rust side).
 */

// ─── Collection ────────────────────────────────────────────────

export interface CollectionInfo {
  name: string;
  description: string | null;
  rootPath: string;
  entryCount: number;
  isGitRepo: boolean;
  currentBranch: string | null;
}

export interface CollectionEntry {
  id: string;
  name: string;
  entry_type: "rest_request" | "grpc_request" | "environment" | "policy" | "chain";
  path: string;
  modified_at: string | null;
  method?: string | null;
}

// ─── Request ───────────────────────────────────────────────────

export interface Request {
  format_version?: number;
  id: string;
  name: string;
  method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS";
  url: string;
  // These fields may be ABSENT in IPC responses (Rust skip_serializing_if)
  headers?: Record<string, string>;
  body?: RequestBody;
  assertions?: Assertion[];
  tags?: string[];
  description?: string | null;
  pre_request_script?: string | null;
  post_response_script?: string | null;
  timeout_ms?: number;
  retry?: { enabled: boolean; max_attempts: number; retry_on: number[]; backoff: string } | null;
}

export type RequestBody =
  | { type: "json"; content: unknown }
  | { type: "text"; content: string }
  | { type: "form_urlencoded"; content: Record<string, string> }
  | { type: "none" };

export interface Assertion {
  description: string;
  source: "status_code" | "body" | "header" | "response_time";
  path: string | null;
  comparison: string;
  target: unknown;
}

export interface GrpcRequest {
  format_version?: number;
  id: string;
  name: string;
  description?: string | null;
  service: string;
  method: string;
  proto_file: string;
  target: string;
  call_type: "unary" | "server_streaming" | "client_streaming" | "bidi_streaming";
  payload: unknown;
  metadata?: Record<string, string>;
  deadline_ms?: number;
  tls?: { enabled: boolean; skip_verify: boolean; ca_cert?: string | null; client_cert?: string | null; client_key?: string | null };
  assertions?: Assertion[];
  tags?: string[];
}

// ─── Execution ─────────────────────────────────────────────────

export interface ExecutionResponse {
  status: number;
  statusText: string;
  headers: Record<string, string>;
  body: string | null;
  elapsedMs: number;
  bodySizeBytes: number;
  assertions: AssertionResult[];
  allPassed: boolean;
  receiptHash: string;
}

export interface AssertionResult {
  description: string;
  passed: boolean;
  actualValue: string | null;
  error: string | null;
}

// ─── Environment ───────────────────────────────────────────────

export interface EnvironmentInfo {
  id: string;
  name: string;
  description: string | null;
  inherits: string | null;
  variables: VariableInfo[];
  isEncrypted: boolean;
}

export interface VariableInfo {
  key: string;
  value: string; // MASKED for secrets ("••••••••")
  isSecret: boolean;
  description: string | null;
}

// ─── Git ───────────────────────────────────────────────────────

export interface GitStatus {
  isGitRepo: boolean;
  currentBranch: string | null;
  headCommit: string | null;
  hasUncommittedChanges: boolean;
  branches: string[];
}

export interface SemanticDiffDto {
  entityId: string;
  entityName: string;
  entityType: string;
  changes: DiffChange[];
}

export interface DiffChange {
  kind: "added" | "removed" | "changed";
  path: string;
  oldValue: string | null;
  newValue: string | null;
}

// ─── IPC Error ─────────────────────────────────────────────────

export interface IpcError {
  code:
    | "NO_COLLECTION"
    | "NOT_FOUND"
    | "VALIDATION_ERROR"
    | "STORAGE_ERROR"
    | "GIT_ERROR"
    | "EXECUTION_ERROR"
    | "POLICY_VIOLATION"
    | "SECURITY_ERROR"
    | "INTERNAL_ERROR";
  message: string;
  details: string | null;
}
