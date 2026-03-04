/**
 * Typed wrapper around Tauri IPC commands.
 *
 * Every function here maps 1:1 to a #[tauri::command] on the Rust side.
 * This is the ONLY file that calls invoke() directly — all other code
 * goes through these typed functions.
 */

import { invoke } from "@tauri-apps/api/core";
import type {
  CollectionInfo,
  CollectionEntry,
  Request,
  GrpcRequest,
  ExecutionResponse,
  EnvironmentInfo,
  GitStatus,
  SemanticDiffDto,
} from "./types";

// ─── Collection ────────────────────────────────────────────────

export async function openCollection(path: string): Promise<CollectionInfo> {
  return invoke<CollectionInfo>("open_collection", { path });
}

export async function initCollection(
  path: string,
  name: string,
): Promise<CollectionInfo> {
  return invoke<CollectionInfo>("init_collection", { path, name });
}

export async function listEntries(): Promise<CollectionEntry[]> {
  return invoke<CollectionEntry[]>("list_entries");
}

/** Rescans disk and returns fresh entries. Call after save/delete. */
export async function refreshEntries(): Promise<CollectionEntry[]> {
  return invoke<CollectionEntry[]>("refresh_entries");
}

export async function closeCollection(): Promise<void> {
  return invoke<void>("close_collection");
}

// ─── Request ───────────────────────────────────────────────────

export async function loadRequest(path: string): Promise<Request> {
  return invoke<Request>("load_request", { path });
}

export async function loadGrpcRequest(path: string): Promise<GrpcRequest> {
  return invoke<GrpcRequest>("load_grpc_request", { path });
}

export async function saveGrpcRequest(folder: string, request: GrpcRequest): Promise<string> {
  return invoke<string>("save_grpc_request", { folder, request });
}

// ─── Proto Introspection ─────────────────────────

export interface ProtoFileEntry {
  path: string;
  name: string;
}

export async function listProtoFiles(): Promise<ProtoFileEntry[]> {
  return invoke<ProtoFileEntry[]>("list_proto_files");
}

export interface ProtoMethod {
  name: string;
  inputType: string;
  outputType: string;
  clientStreaming: boolean;
  serverStreaming: boolean;
  inputSkeleton: unknown;
  callType: string;
}

export interface ProtoService {
  fullName: string;
  name: string;
  methods: ProtoMethod[];
}

export interface IntrospectionResult {
  protoFile: string;
  package: string;
  services: ProtoService[];
  messageTypes: string[];
}

export async function introspectProto(protoPath: string): Promise<IntrospectionResult> {
  return invoke<IntrospectionResult>("introspect_proto_file", { protoPath });
}

// ─── gRPC Execution ──────────────────────────────

export interface GrpcExecutionResponse {
  status: string;
  statusMessage: string;
  responseJson: string | null;
  responseMetadata: Record<string, string>;
  elapsedMs: number;
  bodySizeBytes: number;
  receiptHash: string;
  resolvedTarget: string;
  resolvedService: string;
  resolvedMethod: string;
  payloadSent: string;
}

export async function executeGrpcRequest(requestPath: string, environmentName?: string): Promise<GrpcExecutionResponse> {
  return invoke<GrpcExecutionResponse>("execute_grpc_request", { requestPath, environmentName });
}

export async function saveRequest(
  folder: string,
  request: Request,
): Promise<string> {
  return invoke<string>("save_request", { folder, request });
}

export async function executeRequest(
  requestPath: string,
  environmentName?: string,
): Promise<ExecutionResponse> {
  return invoke<ExecutionResponse>("execute_request", {
    requestPath,
    environmentName: environmentName ?? null,
  });
}

export async function deleteRequest(requestPath: string): Promise<void> {
  return invoke<void>("delete_request", { requestPath });
}

// ─── Environment ───────────────────────────────────────────────

export async function listEnvironments(): Promise<EnvironmentInfo[]> {
  return invoke<EnvironmentInfo[]>("list_environments");
}

export async function setActiveEnvironment(
  name: string | null,
): Promise<void> {
  return invoke<void>("set_active_environment", { name });
}

export async function getActiveEnvironment(): Promise<string | null> {
  return invoke<string | null>("get_active_environment");
}

export interface SaveEnvironmentDto {
  id?: string;
  name: string;
  description?: string | null;
  inherits?: string | null;
  variables: { key: string; value: string; secret: boolean; description?: string | null }[];
}

export async function saveEnvironment(env: SaveEnvironmentDto): Promise<string> {
  return invoke<string>("save_environment", { envDto: env });
}

export async function deleteEnvironment(envName: string): Promise<void> {
  return invoke<void>("delete_environment", { envName });
}

// ─── Git ───────────────────────────────────────────────────────

export async function gitStatus(): Promise<GitStatus> {
  return invoke<GitStatus>("git_status");
}

export async function currentBranch(): Promise<string | null> {
  return invoke<string | null>("current_branch");
}

export async function fileAtCommit(
  path: string,
  commit: string,
): Promise<string> {
  return invoke<string>("file_at_commit", { path, commit });
}

export async function semanticDiff(
  filePath: string,
): Promise<SemanticDiffDto | null> {
  return invoke<SemanticDiffDto | null>("semantic_diff", { filePath });
}

// ─── Import ──────────────────────────────────────

export interface DetectResult {
  format: string;
  formatLabel: string;
}

export async function detectImportFormat(filePath: string): Promise<DetectResult> {
  return invoke<DetectResult>("detect_import_format", { filePath });
}

export interface ImportResponse {
  name: string;
  description: string | null;
  totalRequests: number;
  totalFolders: number;
  totalEnvironments: number;
  skipped: number;
  warnings: string[];
  format: string;
}

export async function importCollection(filePath: string): Promise<ImportResponse> {
  return invoke<ImportResponse>("import_collection", { filePath });
}
