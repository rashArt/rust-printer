//! `GET /printers` — lista de impresoras disponibles en el SO.

use actix_web::{HttpResponse, Responder};
use serde_json::json;

use crate::printers::list_printers;

/// `GET /printers`
///
/// Retorna la lista de impresoras disponibles en Windows (via `EnumPrintersW`).
/// La operación es bloqueante — llamada FFI al SO — por lo que se ejecuta
/// dentro de `spawn_blocking` para no bloquear el executor de tokio.
pub async fn handle_list_printers() -> impl Responder {
    let result = tokio::task::spawn_blocking(list_printers).await;

    match result {
        Ok(Ok(list)) => HttpResponse::Ok().json(list),
        Ok(Err(e)) => {
            tracing::error!("Error listing printers: {}", e);
            HttpResponse::InternalServerError().json(json!({
                "error": format!("Could not list printers: {}", e)
            }))
        }
        Err(e) => {
            tracing::error!("spawn_blocking failed for list printers: {}", e);
            HttpResponse::InternalServerError().json(json!({
                "error": format!("Internal error: {}", e)
            }))
        }
    }
}
