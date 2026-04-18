//! Descubrimiento del primer puerto disponible en la lista de candidatos.

use std::net::TcpListener;

use crate::error::PrinterError;

/// Busca el primer puerto disponible de la lista proporcionada.
///
/// Intenta hacer bind TCP en `127.0.0.1:{port}` para cada candidato.
/// Retorna el primero que logra bindear y libera inmediatamente el listener.
/// Retorna error si ningún puerto está disponible.
pub fn find_available_port(ports: &[u16]) -> Result<u16, PrinterError> {
    for &port in ports {
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(_listener) => {
                // El listener se descarta aquí — actix-web hará su propio bind después
                tracing::debug!("Port {} available", port);
                return Ok(port);
            }
            Err(e) => {
                tracing::debug!("Port {} not available: {}", port, e);
            }
        }
    }

    Err(PrinterError::PortUnavailable {
        ports_tried: ports.to_vec(),
    })
}
