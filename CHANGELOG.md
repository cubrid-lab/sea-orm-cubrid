# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/).

## [0.2.0](https://github.com/cubrid-lab/sea-orm-cubrid/compare/v0.1.0...v0.2.0) (2026-12-23)


### ⚠ BREAKING CHANGES

* make SeaORM transactions commit and roll back on CUBRID ([#69](https://github.com/cubrid-lab/sea-orm-cubrid/issues/69))

### Bug Fixes

* bump MSRV to 1.75, fix rustfmt formatting ([aeb251a](https://github.com/cubrid-lab/sea-orm-cubrid/commit/aeb251a5a16d6e197ff7588e1bc49f729b7640a8))
* make SeaORM transactions commit and roll back on CUBRID ([#69](https://github.com/cubrid-lab/sea-orm-cubrid/issues/69)) ([897176b](https://github.com/cubrid-lab/sea-orm-cubrid/commit/897176bd73be2fa9fc432bebdf7012e558bb7d56))
* map zoned CUBRID values with their zone ([#72](https://github.com/cubrid-lab/sea-orm-cubrid/issues/72)) ([e55fb3f](https://github.com/cubrid-lab/sea-orm-cubrid/commit/e55fb3f99617f6827eb8c8e585f6edbf0469663a))
* reject query results that would lose columns in a SeaORM row ([#68](https://github.com/cubrid-lab/sea-orm-cubrid/issues/68)) ([39920d9](https://github.com/cubrid-lab/sea-orm-cubrid/commit/39920d975f84f00f2668b5109736f4cbc1db146b))
* send typed nulls of unmapped SeaQuery values as NULL ([#67](https://github.com/cubrid-lab/sea-orm-cubrid/issues/67)) ([8b5f322](https://github.com/cubrid-lab/sea-orm-cubrid/commit/8b5f322ae22efc6e8293cc4921cf4b9ab6cabb57))

## [0.1.0] - 2026-03-17

### Added
- Initial project scaffolding
- SeaORM backend for CUBRID database
- Connection management and query execution
- Type mapping for CUBRID data types
- Schema reflection support
- Comprehensive test suite
