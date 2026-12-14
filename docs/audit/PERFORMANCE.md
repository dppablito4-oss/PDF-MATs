# Ensayo de rendimiento

El generador usa únicamente la biblioteca estándar de Python y crea documentos originales sin datos de clientes. El directorio de destino debe estar libre de archivos con los nombres generados.

```sh
python3 docs/audit/fixtures.py target/audit-pdf --large
cargo test --locked -p pdfcraft-ui-egui --lib --no-run
for n in 1 10 50 100 250 500
do
  PDFMATS_SCAN="$PWD/target/audit-pdf/scan-$n.pdf" /usr/bin/time -v cargo test --locked -p pdfcraft-ui-egui --lib measure_single_page_preview -- --ignored --nocapture
done
```

Los archivos de imágenes usan un MiB por hoja y un recorte con giro en la última. Los archivos de etiquetas contienen 49, 50, 51, 100, 500 y 1000 páginas. Se generaron los doce documentos y se comprobó por separado la reapertura, el recuento de páginas, el texto, el giro y el renderizado de la última página con un lector independiente. La variante de CI generó el mismo archivo de diez páginas byte por byte.

El ensayo de PDF-MATs registra bytes de entrada y de vista previa y tiempo de extracción. Exige menos de 2 MiB de salida para estos escaneos y verifica un píxel negro fuera del recorte original. Esta cota mide el archivo temporal, no la memoria máxima. Para comparar con main, usar el diálogo de cuadros de página en ambos binarios en el mismo equipo. Registrar la mediana de tres aperturas, incremento de RSS sobre el documento abierto, tiempo hasta la vista completa, cancelación y memoria tras cerrar. Todavía no hay mediciones de consumo de la aplicación.
