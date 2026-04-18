//! Enum centralizado de errores de rust-printer.
//!
//! Todos los módulos retornan `Result<T, PrinterError>`.
//! No crear tipos de error locales — agregar variantes aquí.

/// Enum centralizado de errores de la aplicación.
#[derive(Debug)]
pub enum PrinterError {
    /// Ninguno de los puertos candidatos estaba disponible para bindear.
    PortUnavailable { ports_tried: Vec<u16> },

    /// El string recibido en `data` no es base64 válido.
    InvalidBase64(String),

    /// La impresora solicitada no existe en el sistema operativo.
    /// Reservado para cuando el driver distinga este caso internamente.
    #[allow(dead_code)]
    PrinterNotFound(String),

    /// El driver del SO rechazó o falló al procesar el trabajo de impresión.
    DriverError(String),

    /// Error de IO genérico (red, archivo, etc.).
    IoError(std::io::Error),
}

impl std::fmt::Display for PrinterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PortUnavailable { ports_tried } =>
                write!(f, "No available port. Tried: {:?}", ports_tried),
            Self::InvalidBase64(msg) =>
                write!(f, "Invalid base64: {}", msg),
            Self::PrinterNotFound(name) =>
                write!(f, "Printer '{}' not found in the system", name),
            Self::DriverError(msg) =>
                write!(f, "Print driver error: {}", msg),
            Self::IoError(e) =>
                write!(f, "IO error: {}", e),
        }
    }
}

impl std::error::Error for PrinterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::IoError(e) => Some(e),
            _ => None,
        }
    }
}

/// Conversión automática desde std::io::Error para usar `?` en contextos de IO.
impl From<std::io::Error> for PrinterError {
    fn from(e: std::io::Error) -> Self {
        Self::IoError(e)
    }
}
