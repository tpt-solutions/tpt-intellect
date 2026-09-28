# tpt-intellect-remote

**External intelligence backends for [tpt-intellect](https://github.com/tpt-solutions/tpt-intellect).**

Not every intelligence source lives in your process. This crate defines the
protocol that lets a backend live somewhere else — another process, another
machine, another service — while still answering the same typed
`IntelligenceRequest` and returning the same typed `IntelligenceResponse`.

## Installation

```toml
[dependencies]
tpt-intellect-remote = "0.1"
```

## Layers

| Layer | Items | Role |
| --- | --- | --- |
| Protocol | `encode_decide`, `decode_decide`, `serve_bytes`, `serve_stream` | The wire format and the server side of it. |
| Transport | `RemoteTransport`, `ProtocolTransport`, `SubprocessTransport` | How bytes actually move. |
| Backend | `RemoteBackend` | A backend that answers over the protocol. |
| Adapters | `FnBackend`, `InferClassificationBackend` | Concrete ways to plug in a source. |

Keeping these separate is the point: the protocol is defined independently of
any transport, so a new transport (HTTP, gRPC, a message bus) does not require
redefining the request format, and a new backend does not require a new
protocol.

## The Jev reference service

A complete, runnable reference implementation of both sides:

```sh
cargo run -p tpt-intellect-remote --features serde --bin jev_service
```

It is the fastest way to see the protocol working end to end, and it doubles as
the worked example for writing your own service.

## Testing without a network

`in_process` lets a remote-style backend be called without any transport. This
means the protocol layer is testable as ordinary Rust code, without binding a
socket, which is why the protocol tests in `tests/remote_protocol.rs` are fast
and deterministic.

## Ecosystem integration

`InferClassificationBackend` and `ModelInfo` adapt
[`tpt-infer`](https://github.com/tpt-solutions/tpt-infer) as a backend, behind
the opt-in `infer` feature. This is the designed seam for the wider TPT
ecosystem; see [`docs/ECOSYSTEM.md`](../../docs/ECOSYSTEM.md).

## Features

| Feature | Default | Effect |
| --- | --- | --- |
| `serde` | off | JSON wire encoding and decoding. |
| `infer` | off | The `tpt-infer` classification backend adapter. |

## Minimum supported Rust version

Rust 1.85 (edition 2024).

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or
[Apache-2.0](../../LICENSE-APACHE), at your option.
