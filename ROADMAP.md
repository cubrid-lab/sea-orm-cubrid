# Roadmap

## Development status: paused

The current experimental SeaORM proxy implementation is retained for reference. New SeaORM features, including the native backend, and releases are paused while the Rust ecosystem evaluates an independent Diesel backend (`diesel-cubrid`, planned). This does not establish Diesel feasibility or transfer SeaORM-specific API contracts.

## Conditions for reconsidering SeaORM

- A supported upstream CUBRID-native SQL generation extension (#28, #38, #44).
- Error-bearing public transactions (#32) and verified generated IDs (#33).
- Actual CUBRID integration and external Cargo consumer verification (#31, #1).

Bug fixes, tests and documentation of the existing proxy continue. The existing issues, PRs, releases and research remain preserved. No 1.0 or other release is scheduled. Critical reports may still be assessed.

## Historical compatibility target

Rust 1.88+ (declared, minimum unverified), SeaORM 1.x, and CUBRID via cubrid-rs. No live database support range is established by current offline CI.
