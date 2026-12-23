<!-- CUBRID-LAB-ICON:START -->
<p align="center">
  <a href="https://github.com/cubrid-lab/brand"><img src="https://raw.githubusercontent.com/cubrid-lab/brand/e55990a6a0b2c3b0d133985951d41e42b62a8588/dist/icons/sea-orm-cubrid.svg" alt="sea-orm-cubrid icon (CUBRID Lab brand repository)" width="120"></a>
</p>
<!-- CUBRID-LAB-ICON:END -->

# sea-orm-cubrid

<!-- BADGES:START -->
[![crates.io](https://img.shields.io/crates/v/sea-orm-cubrid.svg)](https://crates.io/crates/sea-orm-cubrid)
[![CI](https://github.com/cubrid-lab/sea-orm-cubrid/actions/workflows/ci.yml/badge.svg)](https://github.com/cubrid-lab/sea-orm-cubrid/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/cubrid-lab/sea-orm-cubrid)](https://github.com/cubrid-lab/sea-orm-cubrid)
<!-- BADGES:END -->

Experimental SeaORM proxy adapter for CUBRID. The current implementation uses SeaORM's MySQL SQL-generation mode with a native CUBRID transport; a CUBRID-native ORM backend is not yet implemented.

> **Development status: paused.** CUBRID Lab is prioritizing a separate Diesel-based native Rust ORM feasibility project (`diesel-cubrid`, planned). The existing SeaORM implementation and research remain available; no new SeaORM features or release are planned until the upstream native SQL and transaction extension blockers are resolved. The current proxy uses `DbBackend::MySql` and does not establish native CUBRID ORM or reliable transaction support. See [#28](https://github.com/cubrid-lab/sea-orm-cubrid/issues/28), [#32](https://github.com/cubrid-lab/sea-orm-cubrid/issues/32) and [#38](https://github.com/cubrid-lab/sea-orm-cubrid/issues/38).

## Installation

**This crate and the `cubrid-rs` crates are not published on crates.io.** Depend on
a reviewed Git revision (dependency resolution for external consumers is tracked in
[#1](https://github.com/cubrid-lab/sea-orm-cubrid/issues/1)):

```toml
[dependencies]
sea-orm = { version = "1", features = ["proxy"] }
sea-orm-cubrid = { git = "https://github.com/cubrid-lab/sea-orm-cubrid", rev = "<commit>" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }

[patch.crates-io]
cubrid-protocol = { git = "https://github.com/cubrid-lab/cubrid-rs" }
cubrid-client = { git = "https://github.com/cubrid-lab/cubrid-rs" }
cubrid-tokio = { git = "https://github.com/cubrid-lab/cubrid-rs" }
```

## Quick Start

```rust,no_run
use sea_orm::DbErr;

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let db = sea_orm_cubrid::connect("cubrid://dba:@localhost:33000/demodb").await?;

    // Connection smoke check only; ORM SQL and transactions are not verified.
    db.ping().await?;
    Ok(())
}
```

## Architecture

`sea-orm-cubrid` does not fork SeaORM. It adapts `cubrid-tokio` into SeaORM's proxy backend.

```mermaid
flowchart TD
    A[Application] --> B[SeaORM: current MySQL SQL generation]
    B --> C[CubridProxy]
    C --> D[Tokio mutex and cubrid-tokio async client]
    D --> E[CAS Protocol]
    E --> F[CUBRID Server]
```

```mermaid
sequenceDiagram
    participant App as Application
    participant ORM as SeaORM
    participant Proxy as CubridProxy
    participant Client as cubrid-tokio
    participant DB as CUBRID Server
    App->>ORM: Entity/query API
    ORM->>Proxy: Statement (current MySQL generation)
    Proxy->>Proxy: Convert values and acquire client mutex
    Proxy->>Client: await query/execute
    Client->>DB: CAS request
    DB-->>Client: CAS response
    Client-->>Proxy: Result rows or affected count
    Proxy-->>ORM: ProxyRow or ProxyExecResult
    ORM-->>App: Result
```

- SeaORM currently generates SQL using `DbBackend::MySql`; compatibility with CUBRID is not guaranteed.
- `CubridProxy` converts `Statement` values and query result rows.
- `tokio::sync::Mutex` protects shared async client state.

## Current limitations and proposed native backend

The current `Database::connect_proxy(DbBackend::MySql, ...)` path is not a CUBRID-native SQL compiler. Native backend feasibility is tracked in [#28](https://github.com/cubrid-lab/sea-orm-cubrid/issues/28), [#38](https://github.com/cubrid-lab/sea-orm-cubrid/issues/38) and [#44](https://github.com/cubrid-lab/sea-orm-cubrid/issues/44). A failed commit cannot be returned to the caller; the connection refuses later calls instead, and only one transaction at a time per connection is safe ([#32](https://github.com/cubrid-lab/sea-orm-cubrid/issues/32)); every execute currently returns `last_insert_id = 0`, so SeaORM reports `RecordNotInserted` for an auto-increment insert **even though the row is stored** (set the primary key explicitly and do not retry blindly) ([#33](https://github.com/cubrid-lab/sea-orm-cubrid/issues/33)). Do not rely on these paths for production transactional guarantees. Real database integration is tracked in [#31](https://github.com/cubrid-lab/sea-orm-cubrid/issues/31). The manifest declares Rust 1.88; verified minimum support remains tracked in [#26](https://github.com/cubrid-lab/sea-orm-cubrid/issues/26).

## Type Mapping

| SeaQuery `Value` | CUBRID protocol `Value` | Notes |
|---|---|---|
| `Bool(Some(v))` | `Bool(v)` | CUBRID stores BOOLEAN semantics over integer types |
| `Int(Some(v))` | `Int(v)` | direct |
| `BigInt(Some(v))` | `Long(v)` | direct |
| `Float(Some(v))` | `Float(v)` | direct |
| `Double(Some(v))` | `Double(v)` | direct |
| `String(Some(v))` | `String(v)` | direct |
| `Bytes(Some(v))` | `Bytes(v)` | direct |
| null variants | `Null` | mapped to protocol null |

## CUBRID Limitations

- No `RETURNING` support on DML statements
- No native JSON type
- No native BOOLEAN type (modeled via numeric values)

## FAQ

### Why does this use `DbBackend::MySql`?

This is a limitation of the current proxy implementation, not a guarantee of CUBRID SQL compatibility. The proposed native backend must not depend on foreign SQL generation; see the linked feasibility issues.

### Do I need a patched SeaORM?

No. This crate uses the public proxy extension pattern from SeaORM.

### Does this crate include live-database tests?

No. CI runs offline tests and a small live suite (`tests/live_tests.rs`:
transactions and the generated-id limitation) against CUBRID 11.4. Other server
versions and ORM operations are not verified. Run the live suite with
`CUBRID_DSN=cubrid://dba:@localhost:33000/testdb cargo test --test live_tests -- --ignored`.

## Roadmap

See [`ROADMAP.md`](ROADMAP.md) for the pause status and the conditions for reconsidering it.


## Ecosystem

| Package | Description |
|:---|:---|
| [cubrid-rs](https://github.com/cubrid-lab/cubrid-rs) | Native Rust driver (sync + async) |
| [sea-orm-cubrid](https://github.com/cubrid-lab/sea-orm-cubrid) | SeaORM backend for CUBRID (this package) |

## Disclaimer

This project is part of [CUBRID Lab](https://github.com/cubrid-lab), an independent open-source initiative for CUBRID developer tooling, and is not affiliated with, sponsored by, or endorsed by CUBRID Corporation or the official CUBRID project.
