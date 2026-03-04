# API Client — Git-Native API Client

A truly Git-native API client for REST and gRPC, built with Tauri 2.x + React + Rust.

## Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│  apps/desktop (Tauri 2.x)    │  cli (apiclient binary)         │
│  IPC commands → React UI     │  run / diff / merge-driver      │
├──────────────────────────────┴──────────────────────────────────┤
│                     Shared Rust Core                            │
├────────────┬────────────┬──────────┬───────────┬────────────────┤
│ core       │ storage    │ git      │ execution │ security       │
│ Models     │ JSONC R/W  │ gitoxide │ REST      │ age encrypt    │
│ Serializer │ SQLite idx │ Branch   │ gRPC      │ OS keychain    │
│ Variables  │ FileWatch  │ Diff     │ Pipeline  │ Secret scan    │
│            │            │          │ Assertions│                │
├────────────┴────────────┴──────────┴───────────┴────────────────┤
│ policy — Declarative rule engine (block/warn/confirm)           │
└─────────────────────────────────────────────────────────────────┘
```

## Crates

| Crate | Lines | Purpose |
|-------|-------|---------|
| `crates/core` | ~1,600 | Domain models, canonical JSONC serializer, variable resolution, ID generation |
| `crates/storage` | ~860 | File loader/writer, SQLite index cache, file watcher (notify) |
| `crates/git` | ~470 | GitRepository trait, gitoxide adapter, semantic diff engine |
| `crates/execution` | ~960 | REST engine (reqwest), gRPC engine (tonic+prost-reflect), pipeline, assertions |
| `crates/security` | ~470 | age encryption/decryption, OS keychain (keyring), secret scanner |
| `crates/policy` | ~230 | Declarative policy rules, condition matching, violation evaluation |
| `apps/desktop` | ~1,000 | Tauri backend, IPC commands, AppState |
| `cli` | ~1,230 | apiclient run/diff/merge-driver/lint |

## Key Design Decisions

1. **One file per request** — Every request is a `.jsonc` file. No databases. Git tracks everything.
2. **Deterministic serialization** — Sorted keys, consistent formatting. Every save produces byte-identical output for identical content. Eliminates merge noise.
3. **Secrets never cross IPC** — `SecretsManager` lives in Rust. Decrypted values are injected during execution, redacted in receipts. WebView never sees raw secrets.
4. **Branch-aware execution** — Environment inheritance: `.local` → branch overlay → named env → `_base`. Branch detection via gitoxide.
5. **Execution receipts** — Every execution produces a SHA-256 hashed receipt with redacted request, response body hash, timing, assertions, and Git context (branch + commit).

## Collection Structure

```
my-api-collection/
├── collection.jsonc          # Name, description, version
├── requests/
│   ├── _folder.jsonc         # Ordering, shared headers
│   ├── get-users.jsonc       # REST request
│   └── auth/
│       └── login.jsonc
├── environments/
│   ├── _base.jsonc           # Common variables
│   ├── staging.jsonc
│   └── production.jsonc
├── policies/
│   └── production-safety.jsonc
├── schemas/
│   ├── openapi/
│   └── proto/
├── scripts/
├── .apiclient/
│   └── cache/                # SQLite index (gitignored)
├── .local/                   # Local overrides (gitignored)
├── .gitignore
└── .gitattributes            # Merge driver registration
```

## CLI Exit Codes

| Code | Meaning |
|------|---------|
| 0 | All requests succeeded, all assertions passed |
| 1 | At least one assertion failed |
| 2 | At least one request failed (network/timeout/TLS) |
| 3 | Policy violation (execution blocked) |
| 4 | Configuration error |
| 10 | Internal error |

## Stack

- **Desktop**: Tauri 2.x, React + TypeScript
- **Core**: Rust (tokio async runtime)
- **Git**: gitoxide (gix crate)
- **HTTP**: reqwest
- **gRPC**: tonic + prost-reflect (dynamic invocation)
- **Encryption**: age + keyring
- **Storage**: JSONC files + SQLite index cache
- **File watching**: notify (300ms debounce)
