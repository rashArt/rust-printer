//! Enumeración de impresoras del sistema operativo Windows.
//!
//! Usa la API `EnumPrintersW` del Print Spooler para listar las impresoras
//! y `GetDefaultPrinterW` para obtener la impresora predeterminada.

use serde::Serialize;

use crate::error::PrinterError;

/// Información pública de una impresora, serializable directamente en GET /printers.
#[derive(Debug, Clone, Serialize)]
pub struct PrinterInfo {
    /// Nombre exacto tal como el SO lo expone.
    /// Sirve como identificador en los trabajos de impresión posteriores.
    pub name: String,
    /// `true` si es la impresora predeterminada del usuario.
    pub is_default: bool,
}

/// Lista las impresoras disponibles en el sistema operativo.
#[cfg(windows)]
pub fn list_printers() -> Result<Vec<PrinterInfo>, PrinterError> {
    list_windows()
}

/// Obtiene el nombre de la impresora predeterminada del sistema.
/// Retorna `None` si no hay impresora predeterminada o si la API falla.
#[cfg(windows)]
pub fn get_default_printer() -> Option<String> {
    default_windows()
}

// --- Implementación Windows (Print Spooler via EnumPrintersW) ---------------

#[cfg(windows)]
fn list_windows() -> Result<Vec<PrinterInfo>, PrinterError> {
    use windows::Win32::Graphics::Printing::{
        EnumPrintersW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_INFO_4W,
    };
    use windows::core::PCWSTR;

    // Nivel 4: struct mínima con solo pPrinterName, pServerName y Attributes.
    // Suficiente para nuestro caso de uso sin dependencias de GDI/Security.
    const LEVEL: u32 = 4;
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;

    unsafe {
        // --- Primera llamada: consulta el tamaño del buffer necesario ---
        let mut needed: u32 = 0;
        let mut returned: u32 = 0;
        let _ = EnumPrintersW(
            flags,
            PCWSTR::null(),
            LEVEL,
            None,
            &mut needed,
            &mut returned,
        );

        if needed == 0 {
            // Sin impresoras o la consulta falló silenciosamente
            return Ok(vec![]);
        }

        // --- Segunda llamada: buffer del tamaño correcto alineado a 8 bytes ---
        // Vec<u64> garantiza alineación a 8 bytes, necesaria para leer
        // la struct PRINTER_INFO_4W (contiene punteros *mut u16).
        let num_u64 = (needed as usize + 7) / 8;
        let mut buffer: Vec<u64> = vec![0u64; num_u64];

        {
            let buffer_u8: &mut [u8] =
                std::slice::from_raw_parts_mut(buffer.as_mut_ptr() as *mut u8, num_u64 * 8);

            EnumPrintersW(
                flags,
                PCWSTR::null(),
                LEVEL,
                Some(buffer_u8),
                &mut needed,
                &mut returned,
            )
            .map_err(|e| {
                PrinterError::DriverError(format!("EnumPrintersW failed: {}", e))
            })?;
        }

        let default = default_windows();
        let ptr = buffer.as_ptr() as *const PRINTER_INFO_4W;
        let slice = std::slice::from_raw_parts(ptr, returned as usize);

        let mut printers = Vec::with_capacity(returned as usize);
        for info in slice {
            let name = pwstr_to_string(info.pPrinterName.0);
            if name.is_empty() {
                continue;
            }
            let is_default = default.as_deref() == Some(name.as_str());
            printers.push(PrinterInfo { name, is_default });
        }

        Ok(printers)
    }
}

/// Obtiene el nombre de la impresora predeterminada via GetDefaultPrinterW.
#[cfg(windows)]
fn default_windows() -> Option<String> {
    use windows::Win32::Graphics::Printing::GetDefaultPrinterW;
    use windows::core::PWSTR;

    unsafe {
        // Primera llamada: consultar el tamaño del buffer necesario
        let mut len: u32 = 0;
        let _ = GetDefaultPrinterW(PWSTR::null(), &mut len);
        if len == 0 {
            return None;
        }
        let mut buffer = vec![0u16; len as usize];
        let res = GetDefaultPrinterW(PWSTR(buffer.as_mut_ptr()), &mut len);
        if !res.as_bool() {
            return None;
        }
        // Recortar hasta el terminador NUL
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..end]))
    }
}

/// Convierte un puntero UTF-16 (NUL-terminado) a String.
/// SAFETY: el puntero debe ser válido y apuntar a una cadena UTF-16 NUL-terminada.
#[cfg(windows)]
unsafe fn pwstr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    String::from_utf16_lossy(slice)
}
