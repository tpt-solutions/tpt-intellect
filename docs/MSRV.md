# Minimum Supported Rust Version (MSRV) Policy

* Current MSRV: **1.85** (`workspace.package.rust-version` in the root `Cargo.toml`), the
  first stable release supporting the Rust 2024 edition.
* The MSRV is enforced by `rust-version` in the workspace manifest: `cargo` refuses to build
  with an older toolchain rather than silently miscompiling.
* Raising the MSRV is a breaking change under this project's [API stability policy](API_STABILITY.md)
  and requires a version bump, called out in the changelog.
* The MSRV is raised only to adopt a specific language or standard-library feature the
  codebase needs — never speculatively — and CI is updated in the same change to build against
  the new minimum alongside `stable`.
