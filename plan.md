# Plan de correcciones de auditoría — PDF-MATs

Registro paso a paso de los 9 hallazgos detectados en la auditoría de `dppablito4-oss/PDF-MATs` (rama `fix/audit-findings`). Cada punto se resuelve de uno en uno y se actualiza su estado conforme avanza.

---

## Resumen de avance

| # | Prioridad | Problema | Estado |
|---|-----------|----------|--------|
| 1 | Must fix | Modo etiqueta (`Handling::Label`) roto en `compact_dialog.rs` | [x] Corregido |
| 2 | Must fix | `CropPicture::render` reescribe el PDF completo en RAM al abrir *Set Page Boxes* | [x] Corregido |
| 3 | Must fix | Navegación con flechas en vista general de póster pierde el foco | [x] Corregido |
| 4 | Must fix | Error de folleto enmascarado siempre como exceso de *creep* | [x] Corregido |
| 5 | Should fix | Sin CI en `.github/workflows/` | [x] Corregido |
| 6 | Should fix | Duplicación/organización en `compact_dialog.rs` y `body.rs` | [x] Corregido (preview separado a `compact_dialog/preview.rs`) |
| 7 | Should fix | Cadenas nuevas del diálogo de impresión sin traducción al español | [x] Corregido |
| 8 | Should fix | Error de DNI recomienda «girar la hoja» aunque DNI es siempre vertical | [x] Corregido |
| 9 | Nice to have | Metadatos y scripts residuales de `storytold/pdfcraft` | [x] Corregido |

---

## Detalle paso a paso

### 1. Modo etiqueta (`Handling::Label`) roto en el diálogo compacto de impresión
- **Archivos:** `crates/ui-egui/src/workflows/print_ui/compact_dialog.rs`, `crates/ui-egui/src/workflows/print_ui/body.rs`
- **Problema:** Al elegir papel de etiqueta 4×6 (`LABEL_PAPER`), `body::draft_from_fields` cambia `d.handling` a `Handling::Label`, pero `compact_dialog.rs` no tiene botón `"label"` ni rama `"label"` en `match handling.as_str()`, cayendo en `show_size_mode(ui)` con controles inactivos y ocultando `label_flip`.
- **Solución paso a paso:**
  1. Añadir `("label", tl!("Label"))` a `extra_modes` en `show_sizing_group`.
  2. Añadir la rama `"label" => self.show_label_mode(ui)` y el método `show_label_mode` con el checkbox `Flip 180°` (`label_flip`) y nota explicativa.
  3. Mantener coherencia con `body.rs` y `draft.rs`, y añadir/verificar cobertura en tests de impresión.

### 2. Reescritura completa del PDF en RAM al abrir «Configurar cuadros de página»
- **Archivos:** `crates/ui-egui/src/dialogs/pageboxes.rs`
- **Problema:** `CropPicture::render` re-parsea todo el PDF y llama `pdfcraft_cos::write_full(&cos, ...)` sobre el documento entero solo para mostrar 1 página sin `CropBox` ni `Rotate`. En escaneos grandes (100–500 MB) multiplica la RAM y congela la vista previa.
- **Solución paso a paso:**
  1. Revisar si `pdfcraft_organize::extract` (o una extracción de 1 página) permite aislar únicamente la página `page` antes de quitar `CropBox`/`Rotate` y llamar `write_full`, o si `RenderRequest` soporta renderizar el `MediaBox` directo.
  2. Aplicar la opción más pequeña y segura que evite serializar páginas ajenas en memoria.
  3. Verificar que la página renderizada conserva `/Resources`, `/UserUnit` y escala correcta.

### 3. Pérdida de foco al usar flechas en la vista general del póster
- **Archivos:** `crates/ui-egui/src/workflows/print_ui/compact_dialog.rs`
- **Problema:** `paint_poster_overview` llama `response.request_focus()` sin `EventFilter`, por lo que egui mueve el foco fuera del mapa al pulsar cualquier flecha.
- **Solución paso a paso:**
  1. Reemplazar `response.request_focus()` por `ui.ctx().memory_mut(|m| m.request_focus_with_filter(response.id, MODE_TILE_FOCUS_FILTER))` cuando `response.clicked() || response.has_focus()`.
  2. Asegurar que `response.has_focus()` procesa `ArrowLeft/Right/Up/Down` manteniendo el foco dentro del mapa.

### 4. Error de folleto enmascarado como «demasiado desplazamiento (creep)»
- **Archivos:** `crates/ui-egui/src/workflows/print_ui/dialog.rs`, `crates/ui-egui/src/workflows/print_ui/sheet.rs`
- **Problema:** `too_much_creep` es `true` para *cualquier* `Err(_)` de `print::layout` cuando `d.handling == Handling::Booklet && d.creep > 0.0`, tapando errores reales como un medianil demasiado ancho.
- **Solución paso a paso:**
  1. Calcular `layout_error` primero y definir `too_much_creep` solo cuando `layout_error.as_deref() == Some("invalid booklet creep")`.
  2. Verificar que cualquier otro error de `layout_booklet` muestre su mensaje real en la vista previa.

### 5. Recuperar CI mínimo en GitHub Actions
- **Archivos:** `.github/workflows/ci.yml`
- **Problema:** El commit `5824de3` eliminó todos los workflows de CI, dejando los tests y lints sin validación automática.
- **Solución paso a paso:**
  1. Crear `.github/workflows/ci.yml` con un job ligero para `push` y `pull_request`.
  2. Ejecutar `cargo test --locked -p pdfcraft-print -p pdfcraft-automation` y `cargo clippy --locked -p pdfcraft-print -p pdfcraft-automation -p pdfcraft-ui-egui -- -D warnings` (con caché de Cargo).

### 6. Reducir duplicación y acoplamiento entre `compact_dialog.rs` y `body.rs`
- **Archivos:** `crates/ui-egui/src/workflows/print_ui/compact_dialog.rs`, `crates/ui-egui/src/workflows/print_ui/body.rs`, `crates/ui-egui/src/workflows/print_ui/dialog.rs`
- **Problema:** `compact_dialog.rs` concentra 1 859 líneas (marco del diálogo, controles de ajustes y pintado de vista previa/póster) mientras `dialog.rs` sigue reconstruyendo en cada fotograma todas las `PrintSection` de `body::build` solo para `json_fields`/`set_json_field`.
- **Solución paso a paso:**
  1. Separar `compact_dialog.rs` por responsabilidad (`compact_dialog/preview.rs` para el pintado de la hoja y el mapa del póster, dejando el diálogo y sus controles claros y manejables).
  2. Evitar reconstruir `body::build` si no hace falta o limpiar código muerto en `body.rs` sin romper `json_fields`, `set_json_field` ni los tests de integración.

### 7. Traducciones al español faltantes en el diálogo de impresión
- **Archivos:** `crates/ui-egui/src/i18n.rs`, `crates/ui-egui/src/i18n/tests.rs`
- **Problema:** ~18 cadenas nuevas de `compact_dialog.rs` no están en `spanish_print_fallback`, mostrando el diálogo mezclado en español/inglés.
- **Solución paso a paso:**
  1. Recopilar todas las claves `tl!(...)` nuevas de `compact_dialog.rs`, `sheet.rs` y `dialog.rs` que no estén en el catálogo base.
  2. Añadir sus traducciones naturales al español en `spanish_print_fallback` (`crates/ui-egui/src/i18n.rs`).
  3. Añadir un test en `crates/ui-egui/src/i18n/tests.rs` que verifique las nuevas claves en español.

### 8. Mensaje de error contradictorio en impresión de DNI
- **Archivos:** `crates/print/src/sheets/composition.rs`, `crates/print/src/tests.rs`
- **Problema:** `composition::id_cards` dice *"Choose larger paper, turn the sheet or use 100%."*, pero DNI fuerza `Orientation::Portrait` y bloquea el selector de orientación.
- **Solución paso a paso:**
  1. Actualizar el mensaje en `crates/print/src/sheets/composition.rs` a *"Both ID card faces cannot fit at this scale. Choose larger paper or use 100%."*
  2. Actualizar cualquier test que compruebe ese texto exacto.

### 9. Metadatos residuales de `storytold/pdfcraft`
- **Archivos:** `Cargo.toml`, `packaging/windows/sign.ps1`, `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in`
- **Problema:** `Cargo.toml` aún apunta `repository` a `https://github.com/storytold/pdfcraft` y varios archivos de empaquetado conservan URLs de upstream.
- **Solución paso a paso:**
  1. Actualizar `repository` en `Cargo.toml` a `https://github.com/dppablito4-oss/PDF-MATs`.
  2. Actualizar las URLs en `packaging/windows/sign.ps1` y `packaging/linux/ai.storyteller.pdfcraft.metainfo.xml.in`.
