//! Arranque del servidor HTTP de rust-printer.
//!
//! Usa actix-web sin TLS — solo acepta conexiones desde 127.0.0.1.
//! CORS permisivo para peticiones desde aplicaciones web locales.

pub mod routes;
pub mod state;

use std::sync::Arc;
use std::time::Instant;

use actix_cors::Cors;
use actix_web::{App, HttpServer, web};

use crate::print::PrintService;

/// Arranca el servidor HTTP en el puerto indicado.
///
/// Solo acepta conexiones desde `127.0.0.1` (loopback).
/// Bloquea hasta que el servidor recibe señal de apagado (Ctrl+C) o falla.
pub async fn start(port: u16, print_service: Arc<PrintService>) -> std::io::Result<()> {
    let app_state = web::Data::new(state::AppState {
        started: Instant::now(),
        port,
        print_service,
    });

    tracing::info!("HTTP server listening on http://127.0.0.1:{}", port);

    HttpServer::new(move || {
        // CORS permisivo — rust-printer solo escucha en 127.0.0.1,
        // por lo que cualquier origen local es de confianza.
        let cors = Cors::default()
            .allow_any_origin()
            .allow_any_method()
            .allow_any_header()
            .max_age(3600);

        App::new()
            .wrap(cors)
            .app_data(app_state.clone())
            .configure(routes::register)
    })
    .bind(format!("127.0.0.1:{}", port))?
    .run()
    .await
}
