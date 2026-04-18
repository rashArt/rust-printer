//! Driver de impresión Windows para archivos PDF.
//!
//! ## Estrategias (en orden de prioridad)
//!
//! 1. **pdfium (embebido en el binario) + GDI** — `pdfium.dll` está incrustada
//!    en el binario vía `include_bytes!`. Se extrae automáticamente al directorio
//!    del exe en el primer arranque. `Pdfium` se inicializa una sola vez al
//!    construir `WindowsDriver` y se reutiliza en todos los trabajos.
//!
//! 2. **SumatraPDF CLI** — si está instalado en `%ProgramFiles%` o en PATH.
//!
//! Si ambas estrategias fallan se retorna un error claro.

use std::io::Write;
use std::path::Path;
use std::process::Command;

use crate::error::PrinterError;
use crate::print::PrintDriver;

// pdfium.dll embebida — path establecido por build.rs vía cargo:rustc-env.
// El include_bytes! se resuelve en tiempo de compilación (el .exe lleva la DLL dentro).
static PDFIUM_DLL_BYTES: &[u8] = include_bytes!(env!("RUST_PRINTER_PDFIUM_DLL"));

/// Driver Windows. Contiene la instancia de pdfium inicializada una sola vez.
///
/// Pdfium no soporta ciclos init→destroy→init en el mismo proceso de forma
/// fiable. Mantener una única instancia evita ese problema y elimina la
/// sobrecarga de cargar/inicializar la DLL en cada trabajo de impresión.
///
/// Si pdfium no puede cargarse al arrancar, el driver sigue funcionando
/// usando SumatraPDF como respaldo para cada trabajo.
pub struct WindowsDriver {
    /// Instancia de pdfium, `None` si no pudo inicializarse.
    pdfium: Option<pdfium_render::prelude::Pdfium>,
    /// Descripción del motor activo para mostrar en /status y en los logs.
    engine_name: String,
}

impl WindowsDriver {
    /// Construye el driver intentando inicializar pdfium.
    ///
    /// Es infallible: si pdfium falla, el driver funciona en modo SumatraPDF.
    /// Si ninguno está disponible, cada trabajo retornará un error descriptivo.
    pub fn new() -> Self {
        match init_pdfium() {
            Ok(pdfium) => {
                tracing::info!("PDF engine: pdfium (embedded) — initialized successfully");
                Self {
                    pdfium: Some(pdfium),
                    engine_name: "pdfium (embedded)".to_string(),
                }
            }
            Err(e) => {
                tracing::warn!(
                    "pdfium not available: {}. Trying SumatraPDF as fallback.",
                    e
                );
                let engine_name = if find_sumatrapdf().is_some() {
                    tracing::info!("PDF engine: SumatraPDF detected");
                    "SumatraPDF".to_string()
                } else {
                    tracing::warn!(
                        "PDF engine: unavailable — neither pdfium nor SumatraPDF found"
                    );
                    "unavailable".to_string()
                };
                Self {
                    pdfium: None,
                    engine_name,
                }
            }
        }
    }
}

impl PrintDriver for WindowsDriver {
    fn print(&self, printer_name: &str, pdf_bytes: &[u8]) -> Result<(), PrinterError> {
        print_best_method(printer_name, pdf_bytes, self.pdfium.as_ref())
    }

    fn pdf_engine(&self) -> String {
        self.engine_name.clone()
    }
}

// ---------------------------------------------------------------------------
// Orquestador: intenta cada estrategia en orden
// ---------------------------------------------------------------------------

fn print_best_method(
    printer_name: &str,
    pdf_bytes: &[u8],
    pdfium: Option<&pdfium_render::prelude::Pdfium>,
) -> Result<(), PrinterError> {
    // 1. pdfium + GDI — estrategia principal, sin dependencias externas
    if let Some(pdf) = pdfium {
        match print_gdi_pdfium(printer_name, pdf_bytes, pdf) {
            Ok(()) => return Ok(()),
            Err(e) => tracing::warn!(
                "pdfium+GDI failed: {}. Trying SumatraPDF as fallback.",
                e
            ),
        }
    }

    // 2. SumatraPDF CLI — necesita un archivo temporal en disco
    if let Some(sumatra_path) = find_sumatrapdf() {
        tracing::info!(path = %sumatra_path, "Using SumatraPDF as fallback");

        let mut temp_file = tempfile::Builder::new()
            .prefix("rust-printer-")
            .suffix(".pdf")
            .tempfile()
            .map_err(|e| {
                PrinterError::DriverError(format!(
                    "Could not create temp file for SumatraPDF: {}",
                    e
                ))
            })?;

        temp_file.write_all(pdf_bytes).map_err(|e| {
            PrinterError::DriverError(format!("Could not write PDF to temp file: {}", e))
        })?;
        temp_file.flush().map_err(|e| {
            PrinterError::DriverError(format!("Flush of PDF temp file failed: {}", e))
        })?;

        let pdf_path = temp_file
            .path()
            .to_str()
            .ok_or_else(|| {
                PrinterError::DriverError(
                    "Temp file path is not valid UTF-8".to_string(),
                )
            })?
            .to_string();

        // `temp_file` se destruye al final del bloque — archivo eliminado automáticamente
        match print_sumatrapdf(&sumatra_path, printer_name, &pdf_path) {
            Ok(()) => return Ok(()),
            Err(e) => tracing::warn!("SumatraPDF also failed: {}", e),
        }
    }

    // Todas las estrategias fallaron
    Err(PrinterError::DriverError(
        "Could not print the PDF. \
         pdfium+GDI strategy failed and SumatraPDF is not installed or also failed. \
         Install SumatraPDF from https://www.sumatrapdfreader.org/ \
         or check that the build included the embedded pdfium binary."
            .to_string(),
    ))
}

// ---------------------------------------------------------------------------
// Estrategia 1 — pdfium (embebido en el binario) + GDI
// ---------------------------------------------------------------------------
//
// Flujo:
//   PDF bytes → load_pdf_from_byte_slice → CreateDCW → StartDocW →
//   por cada página (DPI real): StartPage → StretchDIBits → EndPage →
//   EndDoc → DeleteDC

fn print_gdi_pdfium(
    printer_name: &str,
    pdf_bytes: &[u8],
    pdfium: &pdfium_render::prelude::Pdfium,
) -> Result<(), PrinterError> {
    use windows::Win32::Graphics::Gdi::{CreateDCW, DeleteDC};
    use windows::core::PCWSTR;

    // Cargar el documento PDF desde los bytes recibidos
    let document = pdfium
        .load_pdf_from_byte_slice(pdf_bytes, None)
        .map_err(|e| {
            PrinterError::DriverError(format!("pdfium could not open PDF: {}", e))
        })?;

    tracing::debug!(pages = document.pages().len(), "PDF loaded with pdfium");

    // Abrir el contexto de dispositivo GDI con la API wide-char (UTF-16)
    let printer_name_w: Vec<u16> = printer_name
        .encode_utf16()
        .chain(std::iter::once(0u16))
        .collect();

    // SAFETY: printer_name_w es válido mientras vive la variable local.
    let hdc = unsafe {
        CreateDCW(
            PCWSTR::null(),                 // driver (NULL = usar nombre del dispositivo)
            PCWSTR(printer_name_w.as_ptr()), // nombre de la impresora
            PCWSTR::null(),                 // puerto (NULL = predeterminado)
            None,                           // DEVMODE (NULL = configuración por defecto)
        )
    };

    if hdc.is_invalid() {
        return Err(PrinterError::DriverError(format!(
            "GDI CreateDCW failed for printer '{}'. \
             Check that the printer name matches the OS name exactly.",
            printer_name
        )));
    }

    // Imprimir páginas; liberar el DC independientemente del resultado
    let result = print_pages_gdi(hdc, &document, printer_name);
    unsafe {
        let _ = DeleteDC(hdc);
    }
    result
}

/// Inicializa pdfium extrayendo la DLL embebida y cargándola.
///
/// Retorna la instancia de `Pdfium` lista para su uso, o un error si
/// la extracción o la carga de la DLL fallan.
fn init_pdfium() -> Result<pdfium_render::prelude::Pdfium, PrinterError> {
    use pdfium_render::prelude::*;

    let dll_path = prepare_pdfium_dll()?;

    let pdfium = Pdfium::new(
        Pdfium::bind_to_library(&dll_path).map_err(|e| {
            PrinterError::DriverError(format!(
                "Could not load pdfium.dll from '{}': {}",
                dll_path.display(),
                e
            ))
        })?,
    );

    tracing::info!(dll = %dll_path.display(), "pdfium.dll loaded — will be reused for all jobs");
    Ok(pdfium)
}

/// Extrae pdfium.dll embebida al directorio del exe (o a %TEMP% como respaldo).
/// Reutiliza el archivo si ya existe para evitar sobrescribir en cada arranque.
fn prepare_pdfium_dll() -> Result<std::path::PathBuf, PrinterError> {
    // 1. Intentar colocar la DLL junto al ejecutable (ruta preferida)
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));

    if let Some(dir) = &exe_dir {
        let dll_next_to_exe = dir.join("pdfium.dll");
        if dll_next_to_exe.exists() {
            return Ok(dll_next_to_exe);
        }
        if std::fs::write(&dll_next_to_exe, PDFIUM_DLL_BYTES).is_ok() {
            tracing::info!(
                dll = %dll_next_to_exe.display(),
                "pdfium.dll extracted next to the executable"
            );
            return Ok(dll_next_to_exe);
        }
    }

    // 2. Respaldo: directorio temporal del SO
    let temp_dll = std::env::temp_dir().join("rust-printer-pdfium.dll");
    if !temp_dll.exists() {
        std::fs::write(&temp_dll, PDFIUM_DLL_BYTES).map_err(|e| {
            PrinterError::DriverError(format!(
                "Could not extract pdfium.dll to '{}': {}",
                temp_dll.display(),
                e
            ))
        })?;
        tracing::info!(dll = %temp_dll.display(), "pdfium.dll extracted to %TEMP%");
    }
    Ok(temp_dll)
}

/// Convierte un &str a Vec<u16> con terminador NUL para APIs Windows W (UTF-16).
fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0u16)).collect()
}

fn print_pages_gdi(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    document: &pdfium_render::prelude::PdfDocument<'_>,
    printer_name: &str,
) -> Result<(), PrinterError> {
    use pdfium_render::prelude::*;
    use windows::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, GetDeviceCaps, LOGPIXELSX,
        LOGPIXELSY, SRCCOPY, StretchDIBits,
    };
    use windows::Win32::Storage::Xps::{DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
    use windows::core::PCWSTR;

    // Registrar el trabajo con nombre visible en la cola de impresión
    let job_name = wide_nul("rust-printer");
    let mut doc_info: DOCINFOW = unsafe { std::mem::zeroed() };
    doc_info.cbSize = std::mem::size_of::<DOCINFOW>() as i32;
    doc_info.lpszDocName = PCWSTR(job_name.as_ptr());

    let job_id = unsafe { StartDocW(hdc, &doc_info) };
    if job_id <= 0 {
        return Err(PrinterError::DriverError(format!(
            "GDI StartDocW failed for printer '{}'",
            printer_name
        )));
    }

    // DPI real de la impresora — obtenido del driver, no hardcodeado.
    // LOGPIXELSX/Y devuelven los puntos por pulgada lógica del dispositivo.
    let dpi_x = unsafe { GetDeviceCaps(hdc, LOGPIXELSX) } as f32;
    let dpi_y = unsafe { GetDeviceCaps(hdc, LOGPIXELSY) } as f32;

    let page_count = document.pages().len();
    tracing::info!(
        printer = printer_name,
        pages = page_count,
        dpi_x = dpi_x,
        dpi_y = dpi_y,
        "Starting GDI print"
    );

    for idx in 0..page_count {
        let page = document.pages().get(idx as _).map_err(|e| {
            unsafe { EndDoc(hdc) };
            PrinterError::DriverError(format!(
                "Could not access page {} of the PDF: {}",
                idx, e
            ))
        })?;

        // Calcular dimensiones del bitmap al DPI real de la impresora.
        // Las páginas PDF se miden en puntos tipográficos (1 punto = 1/72 pulgada).
        // Fórmula: píxeles = (puntos / 72) × DPI
        let width_px = ((page.width().value / 72.0) * dpi_x) as i32;
        let height_px = ((page.height().value / 72.0) * dpi_y) as i32;

        if width_px <= 0 || height_px <= 0 {
            unsafe { EndDoc(hdc) };
            return Err(PrinterError::DriverError(format!(
                "Invalid dimensions on page {} of PDF: {}×{} px",
                idx, width_px, height_px
            )));
        }

        // Renderizar la página a bitmap BGRA con pdfium al DPI real de la impresora
        let config = PdfRenderConfig::new()
            .set_target_width(width_px)
            .set_maximum_height(height_px);

        let bitmap = page.render_with_config(&config).map_err(|e| {
            unsafe { EndDoc(hdc) };
            PrinterError::DriverError(format!(
                "pdfium could not render page {}: {}",
                idx, e
            ))
        })?;

        let bmp_width = bitmap.width();
        let bmp_height = bitmap.height();
        // as_raw_bytes() retorna Vec<u8> con datos BGRA
        let bmp_bytes = bitmap.as_raw_bytes();

        tracing::debug!(
            page = idx,
            width = bmp_width,
            height = bmp_height,
            "Sending page to GDI"
        );

        unsafe {
            // Iniciar la página en el spooler
            if StartPage(hdc) <= 0 {
                EndDoc(hdc);
                return Err(PrinterError::DriverError(format!(
                    "GDI StartPage failed on page {}",
                    idx
                )));
            }

            // Cabecera de bitmap para StretchDIBits (formato BGRA, top-down)
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = bmp_width;
            // biHeight negativo → datos ordenados de arriba a abajo (top-down)
            bmi.bmiHeader.biHeight = -bmp_height;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32; // BGRA: 4 bytes por píxel
            bmi.bmiHeader.biCompression = BI_RGB.0;

            // Destino en el DC: dimensiones del PDF en píxeles del dispositivo.
            // Usar el tamaño exacto del PDF preserva las proporciones de la página.
            let rows = StretchDIBits(
                hdc,
                0,
                0,
                width_px,
                height_px,
                0,
                0,
                bmp_width,
                bmp_height,
                Some(bmp_bytes.as_ptr() as *const _),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );

            if rows == 0 {
                EndDoc(hdc);
                return Err(PrinterError::DriverError(format!(
                    "GDI StretchDIBits failed on page {}",
                    idx
                )));
            }

            let ep = EndPage(hdc);
            if ep <= 0 {
                EndDoc(hdc);
                return Err(PrinterError::DriverError(format!(
                    "GDI EndPage failed on page {}",
                    idx
                )));
            }
        }
    }

    // Finalizar y enviar el trabajo completo al spooler
    let end_result = unsafe { EndDoc(hdc) };
    if end_result <= 0 {
        return Err(PrinterError::DriverError(
            "GDI EndDoc failed while finalizing the print job".to_string(),
        ));
    }

    tracing::info!(
        printer = printer_name,
        pages = page_count,
        "PDF sent to the spooler via GDI"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Estrategia 2 — SumatraPDF CLI
// ---------------------------------------------------------------------------

fn find_sumatrapdf() -> Option<String> {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    let pf86 = std::env::var("ProgramFiles(x86)")
        .unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();

    let candidates = [
        format!(r"{pf}\SumatraPDF\SumatraPDF.exe"),
        format!(r"{pf86}\SumatraPDF\SumatraPDF.exe"),
        format!(r"{local}\SumatraPDF\SumatraPDF.exe"),
    ];

    for path in &candidates {
        if Path::new(path).exists() {
            return Some(path.clone());
        }
    }

    // Buscar en PATH vía where.exe
    if let Ok(output) = Command::new("where").arg("SumatraPDF.exe").output() {
        if output.status.success() {
            let first = String::from_utf8_lossy(&output.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if !first.is_empty() {
                return Some(first);
            }
        }
    }

    None
}

fn print_sumatrapdf(
    sumatra_path: &str,
    printer_name: &str,
    pdf_path: &str,
) -> Result<(), PrinterError> {
    let status = Command::new(sumatra_path)
        .args(["-print-to", printer_name, "-silent", pdf_path])
        .status()
        .map_err(|e| {
            PrinterError::DriverError(format!("Could not execute SumatraPDF: {}", e))
        })?;

    if !status.success() {
        return Err(PrinterError::DriverError(format!(
            "SumatraPDF exited with error {:?} while printing to '{}'",
            status.code(),
            printer_name
        )));
    }

    tracing::debug!(printer = printer_name, "PDF sent via SumatraPDF");
    Ok(())
}
