//! build.rs — Descarga e incrusta pdfium.dll en el binario de Windows.
//!
//! bblanchon/pdfium-binaries proporciona una DLL precompilada.
//! Se usa include_bytes!() en el código fuente para incrustar la DLL directamente
//! en el binario resultante, logrando un único .exe sin archivos externos.
//!
//! En la primera compilación descarga pdfium-win-x64.tgz, extrae pdfium.dll
//! y la guarda en .pdfium-cache/pdfium.dll.
//! Las compilaciones siguientes reutilizan la caché.

fn main() {
    // Solo aplica cuando se compila para Windows
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return;
    }

    let manifest_dir =
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR no definida");

    let cache_dir = std::path::PathBuf::from(&manifest_dir).join(".pdfium-cache");
    let dll_path = cache_dir.join("pdfium.dll");

    if !dll_path.exists() {
        println!("cargo:warning=Descargando pdfium.dll desde bblanchon/pdfium-binaries...");
        std::fs::create_dir_all(&cache_dir)
            .expect("No se pudo crear el directorio .pdfium-cache");
        download_pdfium_dll(&dll_path);
    }

    // Exportar el path absoluto para que driver.rs pueda usar include_bytes!()
    println!(
        "cargo:rustc-env=RUST_PRINTER_PDFIUM_DLL={}",
        dll_path
            .to_str()
            .expect("La ruta de pdfium.dll no es UTF-8 válida")
    );

    // Reejecutar build.rs si se borra la caché o cambia el script
    println!("cargo:rerun-if-changed=.pdfium-cache/pdfium.dll");
    println!("cargo:rerun-if-changed=build.rs");
}

/// Descarga pdfium-win-x64.tgz y extrae bin/pdfium.dll a `dll_path`.
fn download_pdfium_dll(dll_path: &std::path::Path) {
    use std::io::Read;

    let url = "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-win-x64.tgz";

    let response = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .expect("No se pudo construir el cliente HTTP")
        .get(url)
        .send()
        .unwrap_or_else(|e| panic!("No se pudo descargar '{}': {}", url, e));

    if !response.status().is_success() {
        panic!(
            "Descarga de pdfium-win-x64.tgz falló con estado HTTP {}",
            response.status()
        );
    }

    let bytes = response
        .bytes()
        .expect("No se pudieron leer los bytes de la descarga");

    // Descomprimir gzip → tar → extraer bin/pdfium.dll
    let gz_decoder = flate2::read::GzDecoder::new(bytes.as_ref());
    let mut archive = tar::Archive::new(gz_decoder);

    for entry in archive.entries().expect("No se pudo leer el archivo tar") {
        let mut entry = entry.expect("Entrada tar inválida");
        let path = entry.path().expect("Ruta de entrada tar inválida");

        if path.ends_with("pdfium.dll") {
            let mut dll_bytes = Vec::new();
            entry
                .read_to_end(&mut dll_bytes)
                .expect("No se pudo leer pdfium.dll del archivo tar");

            std::fs::write(dll_path, &dll_bytes)
                .expect("No se pudo escribir pdfium.dll en el directorio de caché");

            println!(
                "cargo:warning=pdfium.dll extraída correctamente ({} bytes)",
                dll_bytes.len()
            );
            return;
        }
    }

    panic!(
        "pdfium.dll no encontrada dentro del archivo pdfium-win-x64.tgz. \
         Verifica que la URL y el formato del archivo son correctos."
    );
}
