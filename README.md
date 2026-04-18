# rust-printer

Agente de impresión local para Windows escrito en Rust.
Expone una API HTTP en `127.0.0.1` para que aplicaciones web envíen trabajos de impresión PDF directamente a las impresoras del equipo.

---

## Requisitos

| Herramienta | Versión mínima |
|---|---|
| Rust / Cargo | 1.94.1 (2026-03-25) |
| Windows | 10 / 11 x64 |
| Impresora | Al menos una instalada en el sistema |

> En la primera compilación `build.rs` descarga automáticamente `pdfium.dll` (~7 MB) desde [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries). Se necesita conexión a internet una sola vez.

---

## Inicio rápido

```powershell
# Clonar y entrar al directorio
cd rust-printer

# Compilar y ejecutar (descarga pdfium en la primera vez)
cargo run

# O compilar release
cargo build --release
.\target\release\rust-printer.exe
```

El servicio imprime en consola el puerto activo:

```
INFO rust-printer starting version="0.1.0"
INFO PDF engine: pdfium (embedded)
INFO Service ready — test with: GET http://127.0.0.1:8181/status
INFO HTTP server listening on http://127.0.0.1:8181
```

Detener con **Ctrl+C**.

---

## API

El servicio escucha en `http://127.0.0.1:{puerto}` (primer puerto libre entre 8181 · 8282 · 8383 · 8484).

### `GET /status`

```json
{
  "version": "0.1.0",
  "port": 8181,
  "uptime_seconds": 42,
  "printers_count": 3,
  "pdf_engine": "pdfium (embedded)"
}
```

### `GET /printers`

```json
[
  { "name": "Microsoft Print to PDF", "is_default": true },
  { "name": "OneNote (Desktop)",       "is_default": false }
]
```

### `POST /print`

```json
{
  "printer": "Microsoft Print to PDF",
  "format":  "pdf",
  "data":    "<PDF completo en base64 estándar>"
}
```

- `printer` — opcional; si se omite se usa la impresora predeterminada del sistema.
- `format` — único valor aceptado: `"pdf"`.
- `data` — PDF completo codificado en base64 estándar (RFC 4648).

**Respuestas**

| Código | Descripción |
|--------|-------------|
| `200`  | `{ "job_id": "<uuid>", "status": "queued" }` |
| `400`  | Formato no soportado, base64 inválido o sin impresora predeterminada |
| `404`  | Impresora no encontrada en el sistema |
| `500`  | Error del driver del SO (GDI / SumatraPDF) |

---

## Probar con VS Code

Instala la extensión [REST Client](https://marketplace.visualstudio.com/items?itemName=humao.rest-client) y abre `tests/api.http`.
Haz clic en **Send Request** sobre cualquier bloque `###`.

> No se necesita `"rest-client.skipSslVerification"` — el servidor usa HTTP plano.

---

## Motor PDF

rust-printer usa **pdfium** (embebido en el binario) para renderizar cada página del PDF a bitmap BGRA y enviarlo a GDI, que lo entrega al spooler de Windows.

Si pdfium no puede cargarse al arrancar, se intenta **SumatraPDF** como respaldo (si está instalado en `%ProgramFiles%` o en PATH).

---

## Dependencias principales

| Crate | Versión | Propósito |
|---|---|---|
| `actix-web` | 4 | Servidor HTTP async |
| `actix-cors` | 0.7 | CORS permisivo para localhost |
| `tokio` | 1 | Runtime async |
| `serde` / `serde_json` | 1 | Serialización JSON |
| `base64` | 0.22 | Decodificación del campo `data` |
| `pdfium-render` | 0.9 | Bindings a pdfium (renderizado PDF → bitmap) |
| `windows` | 0.58 | Win32 API: Print Spooler y GDI |
| `uuid` | 1 | Generación de `job_id` |
| `tempfile` | 3 | Archivo temporal para fallback SumatraPDF |
| `tracing` / `tracing-subscriber` | 0.1 / 0.3 | Logging estructurado a stdout |

---

## Variables de entorno

| Variable | Default | Descripción |
|---|---|---|
| `RUST_LOG` | `info` | Nivel de log (`trace`, `debug`, `info`, `warn`, `error`) |

---

## Estructura del proyecto

```
rust-printer/
├── build.rs              # Descarga e incrusta pdfium.dll en compilación
├── Cargo.toml
├── src/
│   ├── main.rs           # Punto de entrada — busca puerto, arranca servidor
│   ├── error.rs          # PrinterError — enum centralizado de errores
│   ├── ports.rs          # find_available_port([8181, 8282, 8383, 8484])
│   ├── printers.rs       # list_printers() / get_default_printer() via Win32
│   ├── print/
│   │   ├── mod.rs        # PrintDriver trait + PrintService
│   │   ├── decoder.rs    # decode_base64()
│   │   └── driver.rs     # WindowsDriver: pdfium+GDI → fallback SumatraPDF
│   └── server/
│       ├── mod.rs        # start() — HttpServer actix-web
│       ├── state.rs      # AppState compartido entre handlers
│       └── routes/
│           ├── mod.rs    # Registro de rutas
│           ├── status.rs
│           ├── printers.rs
│           └── print_job.rs
└── tests/
    └── api.http          # Ejemplos REST Client para VS Code
```

---

## Licencia

MIT © 2026
