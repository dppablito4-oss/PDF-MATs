# Matriz de verificación

| Comprobación | main | PR #6 con cambios locales |
|---|---|---|
| Formato del espacio de trabajo con Rust 1.95 | Pasa | Pasa |
| Metadatos locales de Cargo | Pasa | Pasa |
| Reglas de capas, paridad y atribución | Pasan | Pasan |
| Cálculo aislado con prueba de tamaño inválido | 18 pasan, 1 falla | 22 pasan, incluida la regresión |
| Pruebas completas de Cargo y Clippy | Pendientes | Pendientes |
| Ejecución de escritorio e impresión física | Pendiente | Pendiente |

Se compilaron por separado los módulos de capas, paridad y atribución de xtask, indicando como raíz el árbol analizado. El ensayo aislado de Rust extrajo lógica de composición y pruebas de geometría. Usó tipos auxiliares para matrices, errores, color e impresión del sistema y omitió una comprobación que necesita escribir un PDF. La versión corregida incluye además pruebas de lotes, traducción y errores de folleto. El ensayo no valida tipos del resto del espacio de trabajo ni sustituye las pruebas de integración.

## Pruebas de aceptación pendientes

1. Ejecutar el flujo de CI en Linux con los catálogos fijados. Revisar en particular los tests de impresión, recuperación, formularios, protección, organización y guardado. Comprobar que los tests nuevos se ejecutan y que el informe de idioma contiene datos.
2. Guardar y reabrir un PDF con páginas giradas, anotaciones y formularios. Comparar número de páginas, texto, valores y geometría. Simular cancelación, destino bloqueado y recuperación. Verificar que el original permanece legible y se puede deshacer.
3. Probar 49, 50, 51, 100 y 500 etiquetas, rangos inversos y repetidos, cambios de documento, giro y cancelación durante la preparación. Comparar primera y última hoja con el PDF de salida.
4. Validar DNI al 100 % y 195 %, orden de caras, selección impar, repetir con cero copias y copias fijas, márgenes de 10 mm y separación de 3 mm. Verificar límites de 500 hojas y 10 000 piezas.
5. Probar póster con flechas en los bordes, folleto con medianil excesivo, papel personalizado y dúplex. En Windows, probar controlador desconectado, cambios de impresora, cola y DPI. Comparar con una hoja física.
6. Revisar ventana de 780 × 600, escalas de 100 a 200 %, tema claro y oscuro y acceso con teclado. Verificar que el diseño de etiqueta queda oculto en el modo de área.
7. Ejecutar las comprobaciones de CLI, MCP y WASM del repositorio antes de publicar cambios en los componentes compartidos. Verificar la compatibilidad de macOS donde esté disponible.
