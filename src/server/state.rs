//! Estado de la aplicación compartido entre todos los handlers HTTP.

use std::sync::Arc;
use std::time::Instant;

use crate::print::PrintService;

/// Estado compartido de la aplicación, inyectado en todos los handlers via `web::Data`.
pub struct AppState {
    /// Instante en que arrancó el servidor, usado para calcular el uptime.
    pub started: Instant,
    /// Puerto en el que está escuchando el servidor HTTP.
    pub port: u16,
    /// Servicio de impresión compartido — envía los trabajos al SO.
    pub print_service: Arc<PrintService>,
}
