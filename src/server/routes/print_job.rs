//! `POST /print` — enviar un trabajo de impresión.

use actix_web::{HttpResponse, Responder, web};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::error::PrinterError;
use crate::print::decoder::decode_base64;
use crate::printers::{get_default_printer, list_printers};
use crate::server::state::AppState;

/// Cuerpo de la solicitud `POST /print`.
#[derive(Deserialize)]
pub struct PrintRequest {
    /// Nombre de la impresora de destino.
    /// Si se omite o está vacío, se usa la impresora predeterminada del sistema.
    pub printer: Option<String>,
    /// Contenido del PDF codificado en base64 estándar.
    pub data: String,
    /// Formato del documento. Único valor aceptado: `"pdf"`.
    pub format: String,
}

/// `POST /print`
///
/// Recibe un trabajo de impresión, lo valida y lo envía al driver del SO.
///
/// Respuestas:
/// - `200` — trabajo aceptado: `{ job_id, status: "queued" }`
/// - `400` — formato no soportado, base64 inválido o no hay impresora predeterminada
/// - `404` — impresora especificada no encontrada en el SO
/// - `500` — error del driver del SO
pub async fn handle_print(
    state: web::Data<AppState>,
    body: web::Json<PrintRequest>,
) -> impl Responder {
    let body = body.into_inner();

    // --- Validación del formato -------------------------------------------
    if body.format.to_lowercase() != "pdf" {
        tracing::warn!("Unsupported format '{}' rejected", body.format);
        return HttpResponse::BadRequest().json(json!({
            "error": format!("Format '{}' not supported. Only 'pdf' is accepted.", body.format)
        }));
    }

    // --- Decodificación del base64 ----------------------------------------
    let pdf_bytes = match decode_base64(&body.data) {
        Ok(b) => b,
        Err(PrinterError::InvalidBase64(msg)) => {
            tracing::warn!("Invalid base64 in print request: {}", msg);
            return HttpResponse::BadRequest().json(json!({
                "error": format!("Invalid base64: {}", msg)
            }));
        }
        Err(e) => {
            return HttpResponse::InternalServerError()
                .json(json!({ "error": e.to_string() }));
        }
    };

    if pdf_bytes.is_empty() {
        return HttpResponse::BadRequest().json(json!({
            "error": "The decoded PDF is empty"
        }));
    }

    // --- Resolver el nombre de la impresora --------------------------------
    // Si el cliente no especificó impresora, se usa la predeterminada del sistema.
    let printer_name = match body.printer.filter(|s| !s.trim().is_empty()) {
        Some(name) => name,
        None => match get_default_printer() {
            Some(default) => {
                tracing::info!("No printer specified — using system default: {}", default);
                default
            }
            None => {
                tracing::warn!("No printer specified and no system default found");
                return HttpResponse::BadRequest().json(json!({
                    "error": "No printer specified and no default printer found in the system"
                }));
            }
        },
    };

    // --- Verificar que la impresora existe --------------------------------
    // Se ejecuta en spawn_blocking porque la API FFI es bloqueante.
    let printers = match tokio::task::spawn_blocking(list_printers).await {
        Ok(Ok(list)) => list,
        Ok(Err(e)) => {
            tracing::error!("Error listing printers: {}", e);
            return HttpResponse::InternalServerError().json(json!({
                "error": format!("Could not verify printer: {}", e)
            }));
        }
        Err(e) => {
            tracing::error!("spawn_blocking failed while listing printers: {}", e);
            return HttpResponse::InternalServerError().json(json!({
                "error": format!("Internal error: {}", e)
            }));
        }
    };

    if !printers.iter().any(|p| p.name == printer_name) {
        tracing::warn!("Printer '{}' not found in the system", printer_name);
        return HttpResponse::NotFound().json(json!({
            "error": format!("Printer '{}' not found in the system", printer_name)
        }));
    }

    // --- Enviar al driver del SO ------------------------------------------
    // El driver es bloqueante (FFI + GDI). Se ejecuta en spawn_blocking.
    let job_id = Uuid::new_v4().to_string();
    let svc = state.print_service.clone();
    let p_name = printer_name.clone();

    match tokio::task::spawn_blocking(move || svc.print(&p_name, &pdf_bytes)).await {
        Ok(Ok(())) => {
            tracing::info!(job_id = %job_id, printer = printer_name, "Print job accepted");
            HttpResponse::Ok().json(json!({
                "job_id": job_id,
                "status": "queued"
            }))
        }
        Ok(Err(e)) => {
            tracing::error!(printer = printer_name, "Driver error: {}", e);
            HttpResponse::InternalServerError().json(json!({
                "error": format!("Driver error: {}", e)
            }))
        }
        Err(e) => {
            tracing::error!("spawn_blocking failed for print job: {}", e);
            HttpResponse::InternalServerError().json(json!({
                "error": format!("Internal error: {}", e)
            }))
        }
    }
}
