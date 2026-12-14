# Estabilización de PDF-MATs

Se comparan `main` en `f08a4a51` y el PR #6 en `7ecdf079`. Las correcciones posteriores son locales. La publicación sigue pendiente.

| Área | Trabajo realizado | Condición para cerrar |
|---|---|---|
| Entorno | Rust 1.95, Clippy, rustfmt, bibliotecas Linux y catálogos en la revisión fijada | Compilar ambos árboles con Cargo |
| PR #6 | Selector de etiqueta, vista de página aislada, errores de folleto, traducciones, pruebas y CI | Validar los dos trabajos de CI sobre la nueva revisión |
| Impresión | Geometría aislada y lotes de etiquetas | Validar el diálogo, los PDF impresos y el controlador de Windows |
| Integridad | Revisión de las rutas de guardado y recuperación y sus pruebas existentes | Reabrir documentos editados y simular errores de escritura |
| Rendimiento | Generador de documentos y prueba de extracción instrumentada | Medir tiempo, memoria máxima y respuesta a cancelación |
| Interfaz | Selector accesible, control de giro y prueba de teclado actualizada | Ejecución de egui y revisión visual a distintas escalas |
| Idioma | Comparación de textos literales de impresión con los catálogos y las traducciones locales | Revisar mensajes dinámicos y el instalador |
| Arquitectura | Reglas de capas, paridad y atribución en ambas revisiones | Completar Clippy, CLI y WASM |

Los criterios y resultados están en [hallazgos](FINDINGS.md), [pruebas](TEST_MATRIX.md), [rendimiento](PERFORMANCE.md) y [publicación](RELEASE_CHECKLIST.md). Una prueba escrita queda pendiente hasta ejecutarse con éxito.

## Compatibilidad

Se añade `PrintError::InvalidBookletCreep` con la misma representación de texto. Los consumidores externos con coincidencias exhaustivas deben contemplar esa variante. El motor expone `preview_page` para devolver una página y el mapa entre objetos originales e importados. El diálogo añade a `PrintDraft` la revisión del documento y el avance del recorte. Los literales externos exhaustivos de esa estructura necesitan los campos nuevos. Se mantienen los identificadores de automatización `label` y `label_flip`. No hay migración de documentos ni de preferencias.

El PR #5 se mantiene independiente. Cambia el archivo de bloqueo y siete manifiestos, incluidas bibliotecas de fuentes, imágenes y selección de archivos. Comparar métricas y resultados de renderizado en una rama independiente antes de integrarlo.
