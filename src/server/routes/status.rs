//! `GET /status` — estado actual del servicio.

use actix_web::{HttpResponse, Responder, web};
use serde_json::json;

use crate::printers::list_printers;
use crate::server::state::AppState;

/// `GET /status`
///
/// Retorna información del estado actual del servicio:
/// - `version`:         versión del binario (leída de Cargo.toml en compilación)
/// - `port`:            puerto en el que está escuchando
/// - `uptime_seconds`:  segundos desde que arrancó el servidor
/// - `printers_count`:  número de impresoras detectadas en el SO
/// - `pdf_engine`:      motor PDF activo (pdfium / SumatraPDF / unavailable)
pub async fn handle_status(state: web::Data<AppState>) -> impl Responder {
    let uptime = state.started.elapsed().as_secs();

    // Consulta la cantidad de impresoras actuales.
    // Si la consulta falla, reportamos 0 en lugar de devolver error:
    // el endpoint /status debe responder siempre para el descubrimiento del puerto activo.
    let printers_count = tokio::task::spawn_blocking(list_printers)
        .await
        .ok()
        .and_then(|r| r.ok())
        .map(|l| l.len())
        .unwrap_or(0);

    let pdf_engine = state.print_service.pdf_engine();

    HttpResponse::Ok().json(json!({
        "version":        env!("CARGO_PKG_VERSION"),
        "port":           state.port,
        "uptime_seconds": uptime,
        "printers_count": printers_count,
        "pdf_engine":     pdf_engine
    }))
}
