# Roadmap

The current 0.1.x source is an experimental async SeaORM proxy over CUBRID. Its current MySQL SQL-generation mode is not the proposed native backend.

## Next: establish the supported contract

- Review release and compatibility policy (#23) and the native design (#28).
- Verify upstream extension feasibility against pinned SeaORM versions (#38). If unavailable, document the upstream requirement rather than reuse a foreign dialect.
- Establish error-bearing transaction ownership (#32), generated ID fidelity (#33) and CUBRID value/schema semantics (#39).

## Next: verification and distribution

- Enforce the native-only boundary (#44) and add non-vacuous CUBRID integration tests (#31, #43).
- Verify Rust MSRV (#26), actual coverage (#27) and clean external crate resolution (#1).
- Review release notes (#47) and publish only after the applicable release gate.

## Compatibility evidence

Declared compatibility target: Rust 1.88+ (not yet verified at the minimum) and SeaORM 1.x. Current CI uses stable Rust and offline tests; a CUBRID version support range has not been demonstrated by those tests. SeaORM 2.x feasibility is research, not a supported dependency. No 1.0 date or release commitment is implied.
