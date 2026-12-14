//! A Jev-pattern intelligence service speaking `tpt-intellect/1` over stdio
//! (todo.md Phase 9).
//!
//! Serves [`JevStyleBackend`] — the non-generative, edge-style reference backend — to any
//! client speaking the workspace's line-delimited JSON protocol. This binary is both a
//! working example of the service side and the live peer for the subprocess-IPC
//! integration test.
//!
//! Run standalone:
//!
//! ```sh
//! cargo run -p tpt-intellect-remote --features serde --bin jev_service
//! ```
//!
//! Then send a line such as:
//!
//! ```json
//! {"op":"capabilities"}
//! ```

use std::io::{self, BufReader, Write};
use tpt_intellect_remote::jev::JevStyleBackend;
use tpt_intellect_remote::protocol::serve_stream;

fn main() -> io::Result<()> {
    let jev = JevStyleBackend::new();
    let model = JevStyleBackend::model_info();
    let stdin = io::stdin();
    let mut input = BufReader::new(stdin.lock());
    let stdout = io::stdout();
    let mut output = stdout.lock();

    eprintln!(
        "jev_service: serving {} v{} over tpt-intellect/1 on stdio",
        model.name, model.version
    );
    serve_stream::<serde_json::Value>(&jev, &model, &mut input, &mut output)?;
    output.flush()?;
    eprintln!("jev_service: stdin closed, shutting down");
    Ok(())
}
