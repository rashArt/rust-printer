//! Lógica de impresión de rust-printer.
//!
//! Este módulo es independiente del transporte HTTP: recibe los bytes
//! de un PDF ya decodificado y los envía al sistema de impresión del SO
//! a través de un `PrintDriver`.

pub mod decoder;

#[cfg(windows)]
pub mod driver;

use crate::error::PrinterError;

/// Contrato común para enviar un PDF a una impresora del sistema operativo.
pub trait PrintDriver: Send + Sync {
    /// Envía el PDF a la impresora indicada.
    ///
    /// `printer_name` debe coincidir exactamente con el nombre que
    /// el SO expone (idéntico al que devuelve `printers::list_printers`).
    fn print(&self, printer_name: &str, pdf_bytes: &[u8]) -> Result<(), PrinterError>;

    /// Nombre del motor PDF activo para mostrar en /status y en los logs.
    ///
    /// Ejemplos: `"pdfium (embedded)"`, `"SumatraPDF"`, `"unavailable"`.
    fn pdf_engine(&self) -> String;
}

/// Fachada sobre el driver del SO — se instancia una vez al arrancar
/// el servidor y se comparte entre todos los handlers mediante `Arc`.
pub struct PrintService {
    driver: Box<dyn PrintDriver>,
}

impl PrintService {
    /// Construye el servicio con el driver correspondiente al SO actual.
    pub fn new() -> Result<Self, PrinterError> {
        #[cfg(windows)]
        {
            Ok(Self {
                driver: Box::new(driver::WindowsDriver::new()),
            })
        }
        #[cfg(not(windows))]
        {
            Err(PrinterError::DriverError(
                "rust-printer only supports Windows".to_string(),
            ))
        }
    }

    /// Envía los bytes de un PDF a la impresora indicada.
    ///
    /// Las operaciones del driver son bloqueantes (llamadas FFI al SO).
    /// Invocar siempre desde `tokio::task::spawn_blocking` cuando se llama
    /// desde un contexto async.
    pub fn print(&self, printer_name: &str, pdf_bytes: &[u8]) -> Result<(), PrinterError> {
        self.driver.print(printer_name, pdf_bytes)
    }

    /// Nombre del motor PDF activo.
    pub fn pdf_engine(&self) -> String {
        self.driver.pdf_engine()
    }
}
