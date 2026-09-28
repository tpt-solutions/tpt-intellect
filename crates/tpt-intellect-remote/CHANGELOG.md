# Changelog for `tpt-intellect-remote`

All notable changes to this crate are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
While the crate is pre-`1.0`, minor version bumps may contain breaking changes;
see [`docs/API_STABILITY.md`](../../docs/API_STABILITY.md).

## [Unreleased]

### Added

- Nothing yet.

## [0.1.0] - Unreleased

Initial release. External intelligence backends: the wire protocol, transport abstraction, and concrete adapters including the Jev reference service.

### Added

- `RemoteBackend` - a backend that answers over the `tpt-intellect` protocol rather than in-process.
- `ProtocolTransport` / `RemoteTransport` - the transport seam, so any wire mechanism can be plugged in.
- `SubprocessTransport` - a concrete transport for out-of-process backends.
- `encode_decide` / `decode_decide` - the wire encoding; `serve_bytes` / `serve_stream` - the server side of the same protocol.
- `FnBackend` (in `local`) - wrap a plain closure as a backend, the simplest way to plug in domain logic.
- `in_process` - call a remote-style backend without a transport, which keeps the seam testable.
- `jev` and the `jev_service` binary - a Jev-pattern reference service; run with `cargo run -p tpt-intellect-remote --features serde --bin jev_service`.
- `InferClassificationBackend` and `ModelInfo` - the `tpt-infer` adapter behind the `infer` feature (off by default).
- `serde` feature - JSON wire encoding (off by default).

[Unreleased]: https://github.com/tpt-solutions/tpt-intellect/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-intellect/releases/tag/v0.1.0
