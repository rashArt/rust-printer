//! Decodificación de base64 para los trabajos de impresión entrantes.

use base64::{Engine as _, engine::general_purpose};

use crate::error::PrinterError;

/// Decodifica una cadena base64 estándar a un vector de bytes.
///
/// Retorna `PrinterError::InvalidBase64` con un mensaje descriptivo
/// si la cadena no es base64 válido según el alfabeto estándar.
pub fn decode_base64(data: &str) -> Result<Vec<u8>, PrinterError> {
    general_purpose::STANDARD
        .decode(data)
        .map_err(|e| PrinterError::InvalidBase64(e.to_string()))
}
