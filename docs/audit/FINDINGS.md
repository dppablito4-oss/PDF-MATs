# Hallazgos por prioridad

## P1 · Vista de cuadros de página

En `main`, el diálogo serializa todo el archivo. El PR #6 evita la escritura si la página está sin recorte ni giro, pero la escritura incremental todavía copia el original cuando hay que cambiar esos atributos. Abrir la última página de `scan-500.pdf` y solicitar la vista completa reproduce esa ruta.

La corrección importa una sola página mediante el mismo mecanismo interno que usa la extracción de páginas, descarta recursos gráficos sin uso y renderiza el índice cero del resultado. Evita copiar marcadores, metadatos y adjuntos de ámbito documental. La tabla privada de referencias conserva las preferencias de visualización tras la segunda renumeración del guardado. El original permanece intacto. La prueba instrumentada exige que se vea el cuadrado fuera del recorte. Faltan mediciones de RAM y comprobaciones de capas, formularios y archivos cifrados. Los recursos compartidos todavía pueden elevar el pico durante la importación.

## P1 · Lotes de etiquetas

En `main` y el PR, `read_label_crops` ordenaba y truncaba la selección a 50 páginas distintas. En una selección de 51, la última podía imprimirse entera. Ahora se procesan dos páginas por pasada. Se desactiva la impresión hasta completar la preparación y se invalida el resultado al cambiar de documento, revisión o selección. Cambiar de modo o cerrar el diálogo detiene las siguientes pasadas. Se propagan los fallos de renderizado. Una página en blanco puede carecer de recorte.

La planificación por lotes pasó la prueba aislada. Falta comprobar la interfaz con 51 páginas. Cada lote vuelve a abrir el renderizador y recorrer el árbol de páginas. Un cambio de formulario o de un script WillPrint justo antes de imprimir fuerza una actualización síncrona. Medir estos dos costes con documentos grandes.

## P1 · Selección de etiqueta y automatización

El PR añadía la vista de etiqueta sin incluir su selector. En `main` una prueba exigía ocultarlo deliberadamente. El cambio de comportamiento aprobado incorpora el selector al diálogo compacto y a la definición de campos del diálogo. La selección de un área sigue limitada al ajuste de página. Se actualizó la prueba para comprobar carga del papel 4×6, giro, restauración del papel y navegación por teclado. Pendiente de ejecución integrada.

## P2 · Geometría de etiquetas

La prueba nueva con una página de ancho cero falla en la lógica de `main`. El cálculo aceptaba tamaños inválidos. Ahora se rechazan valores no positivos o no finitos antes de calcular la transformación. La prueba aislada pasa después del cambio.

## P2 · Folletos y lenguaje

El error por desplazamiento excesivo se distingue del medianil inválido mediante una variante de error. La prueba aislada valida ambas condiciones. Se añadieron traducciones para el diálogo, los mensajes de composición y errores de dimensiones. Se comprobó la conservación de los marcadores de sustitución en las 30 cadenas adicionales detectadas con los catálogos fijados.

## Cobertura transversal

Los controles de capas abarcaron 39 paquetes sin infracciones. El inventario de paridad contiene 862 funciones, 23 no aplicables, 476 declaradas completas y 134 parciales. Hay 102 funciones declaradas completas sin herramienta de automatización asociada. Esta cifra describe la cobertura de automatización, no un recuento de defectos. El control de atribuciones validó 136 recursos del repositorio, 24 integrados por dependencias y 22 de descarga durante la compilación.

En el motor, `check_save` comprueba la reapertura y el número de páginas cuando hay un editor. La ruta de guardar la impresión usa la intención de escritura SaveAs y devuelve el error al diálogo. Hay pruebas para fallo de guardado, reintento de recuperación y cifrado. Este repaso estático no demuestra que todas las rutas protejan los datos. Quedan pendientes la ejecución y la comparación del contenido guardado.
