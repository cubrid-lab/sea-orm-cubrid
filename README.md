<!-- CUBRID-LAB-ICON:START -->
<p align="center">
  <a href="https://github.com/cubrid-lab/brand"><img src="https://raw.githubusercontent.com/cubrid-lab/brand/e55990a6a0b2c3b0d133985951d41e42b62a8588/dist/icons/sea-orm-cubrid.svg" alt="sea-orm-cubrid icon (CUBRID Lab brand repository)" width="120"></a>
</p>
<!-- CUBRID-LAB-ICON:END -->

# sea-orm-cubrid

<!-- BADGES:START -->
[![crates.io](https://img.shields.io/crates/v/sea-orm-cubrid.svg)](https://crates.io/crates/sea-orm-cubrid)
[![CI](https://github.com/cubrid-lab/sea-orm-cubrid/actions/workflows/ci.yml/badge.svg)](https://github.com/cubrid-lab/sea-orm-cubrid/actions/workflows/ci.yml)
[![Coverage](https://img.shields.io/badge/coverage-95%25%2B-brightgreen.svg)](https://github.com/cubrid-lab/sea-orm-cubrid)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/cubrid-lab/sea-orm-cubrid)](https://github.com/cubrid-lab/sea-orm-cubrid)
<!-- BADGES:END -->

Experimental SeaORM proxy adapter for CUBRID via `ProxyDatabaseTrait`.

> **Development status: paused.** CUBRID Lab is prioritizing a separate Diesel-based native Rust ORM feasibility project (`diesel-cubrid`, planned). The existing SeaORM implementation and research remain available; no new SeaORM features or release are planned until the upstream native SQL and transaction extension blockers are resolved. The current proxy uses `DbBackend::MySql` and does not establish native CUBRID ORM or reliable transaction support. See [#28](https://github.com/cubrid-lab/sea-orm-cubrid/issues/28), [#32](https://github.com/cubrid-lab/sea-orm-cubrid/issues/32) and [#38](https://github.com/cubrid-lab/sea-orm-cubrid/issues/38).

## Installation

```toml
[dependencies]
sea-orm = { version = "1", features = ["proxy"] }
sea-orm-cubrid = "0.1"
```

## Quick Start

```rust,no_run
use sea_orm::{EntityTrait, DbErr};

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let db = sea_orm_cubrid::connect("cubrid://dba:@localhost:33000/demodb").await?;

    // Use SeaORM as usual.
    // let models = cake::Entity::find().all(&db).await?;

    db.ping().await?;
    Ok(())
}
```

## Architecture

`sea-orm-cubrid` does not fork SeaORM. It adapts `cubrid-tokio` into SeaORM's proxy backend.

```mermaid
flowchart TD
    A[Application] --> B[SeaORM]
    B --> C[sea-orm-cubrid\nProxyDatabaseTrait]
    C --> D[cubrid-client\nSync Client]
    D --> E[CAS Protocol]
    E --> F[CUBRID Server]

    C -. async to sync bridge via spawn_blocking .-> D
```

```mermaid
sequenceDiagram
    participant App as Application
    participant ORM as SeaORM (async)
    participant Proxy as sea-orm-cubrid (ProxyDatabaseTrait)
    participant Client as cubrid-client (sync)
    participant CAS as CAS Protocol
    participant DB as CUBRID Server

    App->>ORM: Entity/query API call
    ORM->>Proxy: execute/query with Statement
    Proxy->>Proxy: spawn_blocking delegation
    Proxy->>Client: sync execute/query
    Client->>CAS: wire protocol request
    CAS->>DB: brokered SQL execution
    DB-->>CAS: result set / status
    CAS-->>Client: protocol response
    Client-->>Proxy: rows / affected count
    Proxy-->>ORM: ProxyRow / ExecResult
    ORM-->>App: async result
```

- SeaORM SQL generation uses `DbBackend::MySql` for CUBRID-compatible SQL.
- `CubridProxy` converts `Statement` values and query result rows.
- `tokio::sync::Mutex` protects shared async client state.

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

SeaORM and SeaQuery already provide robust MySQL SQL generation, which is the closest backend family to CUBRID syntax for common ORM operations.

### Do I need a patched SeaORM?

No. This crate uses the public proxy extension pattern from SeaORM.

### Does this crate include live-database tests?

No. Test coverage is offline and deterministic.

## Roadmap

See [`ROADMAP.md`](ROADMAP.md) for this project's direction and next milestones.


## Ecosystem

| Package | Description |
|:---|:---|
| [cubrid-rs](https://github.com/cubrid-lab/cubrid-rs) | Native Rust driver (sync + async) |
| [sea-orm-cubrid](https://github.com/cubrid-lab/sea-orm-cubrid) | SeaORM backend for CUBRID (this package) |

## Disclaimer

This project is part of [CUBRID Lab](https://github.com/cubrid-lab), an independent open-source initiative for CUBRID developer tooling, and is not affiliated with, sponsored by, or endorsed by CUBRID Corporation or the official CUBRID project.
