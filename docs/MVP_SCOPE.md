# MVP Scope — Git-Native API Client v0.1.0

## IN SCOPE (Must Ship)

### Phase 1 — Foundation (Weeks 1–4)
- Rust domain models: Request, GrpcRequest, Environment, Assertion, ExecutionReceipt, PolicyRule
- Canonical JSONC serializer (sorted keys, deterministic output)
- Storage engine: file loader, index cache (SQLite), file watcher (notify)
- Monorepo with shared core crate (desktop + CLI consume same library)
- Tauri 2.x shell with React + TypeScript scaffold
- Collection tree UI (lazy-loaded from index)

### Phase 2 — REST Execution (Weeks 5–8)
- Environment system with inheritance (_base → env → branch overlay → .local)
- Variable resolution engine ({{var}} substitution)
- REST execution pipeline: resolve → policy check → pre-script → send → post-script → assert → receipt
- reqwest-based HTTP client with TLS/proxy config
- Execution receipts with SHA-256 content hash
- Response viewer with syntax highlighting (JSON, XML, HTML)
- Basic assertions (status code, body JSONPath, header existence)
- Pre/post-request scripting via embedded JS sandbox (boa_engine for MVP, Deno later)

### Phase 3 — Git Integration + gRPC (Weeks 9–14)
- Git adapter: branch detection (.git/HEAD watch), branch-aware context switching
- Structured diff abstraction (field-level, not line-level)
- Custom merge driver binary (apiclient merge-driver)
- gRPC execution: .proto file loading, dynamic message serialization (prost-reflect)
- Unary + server-streaming RPC support
- Protobuf response visualization
- Schema-driven editing: OpenAPI spec loading for REST autocomplete

### Phase 4 — Security + Ship (Weeks 15–20)
- age-encrypted environment files (.env.enc.jsonc)
- OS keychain integration (macOS Keychain, Windows Credential Manager)
- Secret injection at runtime (never crosses IPC to WebView)
- Policy engine: declarative rules, block/warn on production writes
- Pre-commit hook (secret pattern scanning)
- CLI: apiclient run, apiclient diff, apiclient merge-driver
- Auto-updater (Tauri built-in)
- Installer packaging: .dmg (macOS), .msi (Windows)
- Secret redaction in receipts and logs

## NON-GOALS (Consciously Deferred to v0.2+)

| Feature | Reason for deferral |
|---|---|
| Multi-protocol chains (REST → gRPC) | MVP focuses on single-request excellence |
| GraphQL support | Phase 2 via WASM plugin system |
| WASM plugin system | Architecture designed for it, but built post-MVP |
| Contract testing | Requires stable execution + assertion model first |
| Time-travel debugging | Needs 3+ months of execution receipts to be useful |
| Environment promotion pipelines | Enterprise feature, not needed for adoption |
| Team key distribution (age) | MVP supports single-developer encryption only |
| SAML/SSO | Enterprise tier, post-PMF |
| Bidirectional gRPC streaming | Unary + server-streaming covers 90% of use cases |
| API change review workflow (PR comments) | Diff engine ships; PR integration is post-MVP |
| Snapshot regression testing | CLI ships; snapshot comparison is v0.2 |

## PRODUCTION-GRADE REQUIREMENTS (Non-Negotiable in v0.1)

1. **Storage Engine** — Deterministic serialization, canonical output, one-file-per-request
2. **File Format** — format_version field, migration-aware parser, backward compat guaranteed
3. **Secret Handling** — age encryption, keychain integration, IPC redaction
4. **Execution Receipt Hashing** — SHA-256 content addressing, immutable records
5. **Git Merge Driver** — Correct structural three-way merge for non-conflicting changes

## 4-PHASE DEVELOPMENT PLAN

```
Phase 1 (Wk 1-4)    Phase 2 (Wk 5-8)    Phase 3 (Wk 9-14)   Phase 4 (Wk 15-20)
┌──────────────┐    ┌──────────────┐    ┌──────────────┐    ┌──────────────┐
│ Domain Models │    │ REST Engine   │    │ Git Adapter   │    │ age Encrypt  │
│ Storage Engine│    │ Env System    │    │ Branch Detect │    │ Keychain     │
│ JSONC Serial. │    │ Var Resolve   │    │ Semantic Diff │    │ Policy Engine│
│ File Watcher  │    │ Assertions    │    │ Merge Driver  │    │ Pre-commit   │
│ Tauri Shell   │    │ Receipts      │    │ gRPC Engine   │    │ CLI          │
│ React Scaffold│    │ Script Engine │    │ Proto Loading │    │ Auto-updater │
│ Collection UI │    │ Response View │    │ Schema Edit   │    │ Installers   │
└──────────────┘    └──────────────┘    └──────────────┘    └──────────────┘
     FOUNDATION          EXECUTION         GIT + gRPC        SECURITY + SHIP
```
