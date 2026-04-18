//! Punto de entrada de rust-printer.
//!
//! Inicializa el logger a stdout, busca un puerto libre en [8181,8282,8383,8484],
//! construye el PrintService (inicializa pdfium) y lanza el servidor HTTP.
//! Sin tray icon, sin autostart, sin instalación. Detener con Ctrl+C.

use std::sync::Arc;

mod error;
mod ports;
mod print;
mod printers;
mod server;

const CANDIDATE_PORTS: &[u16] = &[8181, 8282, 8383, 8484];

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ── 1. Logger a stdout ──────────────────────────────────────────────────
    // Lee el nivel de log desde la variable de entorno RUST_LOG.
    // Default: info. Para debug: set RUST_LOG=debug
    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string());
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::new(&filter),
        )
        .with_target(false)
        .init();

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        "rust-printer starting"
    );

    // ── 2. Descubrir puerto disponible ──────────────────────────────────────
    let port = ports::find_available_port(CANDIDATE_PORTS)?;

    // ── 3. Construir el servicio de impresión (carga pdfium) ────────────────
    let print_service = Arc::new(print::PrintService::new()?);
    tracing::info!("PDF engine: {}", print_service.pdf_engine());

    tracing::info!(
        "Service ready — test with: GET http://127.0.0.1:{}/status",
        port
    );

    // ── 4. Arrancar el servidor HTTP (bloquea hasta Ctrl+C) ─────────────────
    server::start(port, print_service).await?;

    Ok(())
}
