use actix_web::web;

pub mod print_job;
pub mod printers;
pub mod status;

/// Registra todas las rutas de la API en el configurador de actix-web.
///
/// Rutas expuestas:
/// - `GET  /status`   → versión, puerto activo, uptime y motor PDF
/// - `GET  /printers` → lista de impresoras del SO
/// - `POST /print`    → enviar trabajo de impresión
pub fn register(cfg: &mut web::ServiceConfig) {
    cfg.service(web::resource("/status").route(web::get().to(status::handle_status)))
        .service(
            web::resource("/printers")
                .route(web::get().to(printers::handle_list_printers)),
        )
        .service(
            web::resource("/print")
                .route(web::post().to(print_job::handle_print)),
        );
}
