//! OS20 Workbench helper. The VS Code extension starts it and talks JSON-RPC
//! over stdin/stdout (one JSON object per line). Logs go to stderr.

mod authz;
mod config;
mod device;
mod error;
mod licence;
mod machine;
mod rpc;
mod session;
mod store;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[tokio::main]
async fn main() {
    let cfg = match config::Config::from_args(std::env::args().skip(1)) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("os20-sidecar: {e}");
            std::process::exit(2);
        }
    };
    let app = match rpc::App::new(cfg) {
        Ok(app) => app,
        Err(e) => {
            eprintln!("os20-sidecar: {e}");
            std::process::exit(1);
        }
    };

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Ok(Some(line)) = lines.next_line().await {
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<rpc::Request>(&line) {
            Ok(req) => app.handle(req).await,
            Err(e) => serde_json::json!({
                "id": null,
                "error": { "code": "BAD_REQUEST", "message": e.to_string() },
            }),
        };
        let mut out = response.to_string();
        out.push('\n');
        if stdout.write_all(out.as_bytes()).await.is_err() || stdout.flush().await.is_err() {
            break;
        }
    }
}
