# Auditoría del PR #6 de PDF-MATs

Base revisada en `f08a4a51`. Versión original del PR en `7ecdf079`. Los cambios locales siguen pendientes de verificación integrada.

| Área | Implementación local | Verificación pendiente |
|---|---|---|
| Etiquetas | Selector 4×6, giro de 180° y campos de automatización | Ejecutar la prueba de interacción y restauración del papel |
| Cuadros de página | Importación de una página y reasignación de referencias | Medir memoria y revisar documentos cifrados y con capas |
| Póster | Conservación del foco al pulsar flechas | Ejecutar la prueba de teclado con egui |
| Folleto | Error tipificado para desplazamiento excesivo | Verificar los mensajes del diálogo |
| CI | Pruebas de UI, motor y organización, controles de formato y compilación Windows | Ejecutar la nueva configuración en GitHub |
| Refactorización | Vista previa en un módulo dedicado | Comparar visualmente la interfaz |
| Español | Traducciones locales y pruebas de claves | Revisar el informe completo con los catálogos |
| DNI | Mensaje coherente con la orientación fija | Confirmar el tamaño físico |
| Identidad | Enlaces del repositorio en manifiesto y empaquetado | Revisar los paquetes generados |

Se han tratado también dos problemas de main en etiquetas, el límite silencioso de 50 páginas distintas y la aceptación de dimensiones inválidas. La [auditoría transversal](docs/audit/MASTER_PLAN.md) registra las comprobaciones realizadas y los riesgos abiertos.
