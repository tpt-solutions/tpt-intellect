//! Transports for the remote protocol (todo.md Phase 9, "generic HTTP/IPC adapter where
//! appropriate").
//!
//! A [`RemoteTransport`] moves protocol bytes in both directions. Three implementations
//! ship here, all dependency-free:
//!
//! * [`ProtocolTransport`] — an in-process loopback around any byte handler: the transport
//!   used by tests and by embedders that host the service in the same process.
//! * [`SubprocessTransport`] — real IPC: a child process speaking line-delimited JSON over
//!   stdio (see the `jev_service` binary for the service side).
//! * HTTP is deliberately **not** implemented here: it requires a client dependency, and
//!   this crate is dependency-free. [`RemoteTransport`] is the seam — an HTTP adapter is a
//!   thin `round_trip` over any HTTP client, wrapping the identical protocol bytes.
//!
//! Every transport must be `Send + Sync`: a [`crate::RemoteBackend`] can be shared across
//! threads like any backend.

use std::io;
use std::sync::Mutex;

/// The byte handler behind [`ProtocolTransport`].
type ByteHandler = Box<dyn Fn(&[u8]) -> io::Result<Vec<u8>> + Send + Sync>;

/// Moves one protocol request to a remote service and returns its response bytes.
pub trait RemoteTransport: core::fmt::Debug + Send + Sync {
    /// Performs one synchronous round trip.
    ///
    /// # Errors
    /// IO failures (connection loss, EOF, timeouts) propagate as [`io::Error`].
    fn round_trip(&self, request: &[u8]) -> io::Result<Vec<u8>>;
}

/// An in-process transport: hands request bytes to a handler function and returns its
/// response bytes. The handler is typically [`crate::protocol::serve_bytes`] over a local
/// backend — the fastest possible "remote", and the way tests exercise the protocol.
pub struct ProtocolTransport {
    handler: ByteHandler,
}

impl core::fmt::Debug for ProtocolTransport {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ProtocolTransport").finish_non_exhaustive()
    }
}

impl ProtocolTransport {
    /// Wraps a byte handler as a transport.
    #[must_use]
    pub fn new(handler: impl Fn(&[u8]) -> io::Result<Vec<u8>> + Send + Sync + 'static) -> Self {
        Self {
            handler: Box::new(handler),
        }
    }
}

impl RemoteTransport for ProtocolTransport {
    fn round_trip(&self, request: &[u8]) -> io::Result<Vec<u8>> {
        (self.handler)(request)
    }
}

/// Pipes to and from a child process speaking line-delimited JSON over stdio.
///
/// One round trip is one line out, one line back. The child is killed when the transport
/// drops. See the `jev_service` binary for a service implementation.
pub struct SubprocessTransport {
    child: Mutex<std::process::Child>,
    pipes: Mutex<Pipes>,
}

struct Pipes {
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
}

impl core::fmt::Debug for SubprocessTransport {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SubprocessTransport")
            .finish_non_exhaustive()
    }
}

impl SubprocessTransport {
    /// Spawns `program` with `args` as a protocol service.
    ///
    /// The child's stdin and stdout are piped; stderr is inherited so service-side
    /// diagnostics stay visible.
    ///
    /// # Errors
    /// Propagates the spawn failure as [`io::Error`].
    pub fn spawn(
        program: impl AsRef<std::path::Path>,
        args: &[impl AsRef<std::ffi::OsStr>],
    ) -> io::Result<Self> {
        let mut command = std::process::Command::new(program.as_ref());
        command
            .args(args.iter().map(AsRef::as_ref))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit());
        let mut child = command.spawn()?;
        let stdin = child.stdin.take().expect("stdin was piped");
        let stdout = child.stdout.take().expect("stdout was piped");
        Ok(Self {
            child: Mutex::new(child),
            pipes: Mutex::new(Pipes {
                stdin,
                stdout: std::io::BufReader::new(stdout),
            }),
        })
    }
}

impl RemoteTransport for SubprocessTransport {
    fn round_trip(&self, request: &[u8]) -> io::Result<Vec<u8>> {
        // Protocol requests are single-line JSON: newline-framed writes are unambiguous.
        let mut pipes = self
            .pipes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        use std::io::Write;
        pipes.stdin.write_all(request)?;
        pipes.stdin.write_all(b"\n")?;
        pipes.stdin.flush()?;
        let Some(mut line) =
            crate::protocol::read_bounded_line(&mut pipes.stdout, crate::protocol::MAX_LINE_BYTES)?
        else {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the service closed the pipe",
            ));
        };
        while matches!(line.last(), Some(b'\n' | b'\r')) {
            line.pop();
        }
        Ok(line)
    }
}

impl Drop for SubprocessTransport {
    fn drop(&mut self) {
        let mut child = self
            .child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;

    #[test]
    fn protocol_transport_loops_bytes_back() {
        let transport = ProtocolTransport::new(|bytes| Ok(bytes.to_vec()));
        let response = transport.round_trip(b"ping").unwrap();
        assert_eq!(response, b"ping");
    }

    #[test]
    fn protocol_transport_propagates_handler_errors() {
        let transport =
            ProtocolTransport::new(|_| Err(io::Error::new(ErrorKind::BrokenPipe, "handler down")));
        let error = transport.round_trip(b"ping").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::BrokenPipe);
    }
}
