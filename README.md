# PDF-MATs

Aplicación de escritorio para leer, organizar e imprimir PDF en una copiadora. Está basada en [PdfCraft](https://github.com/storytold/pdfcraft), del equipo de ArtCraft y sus colaboradores, y usa Rust con egui.

## Fase 1

- Cinta superior plegable con accesos para edición, conversión, páginas, escaneo e impresión.
- Diálogo de impresión con rango, escala, orientación y modo de composición. La vista previa indica el tamaño de papel y las páginas incluidas en cada hoja.
- Integración con el diálogo del controlador en Windows mediante el motor de impresión de PdfCraft.

La integración de las herramientas de [Pablito Leans](https://github.com/dppablito4-oss/pablito-leans) corresponde a una fase posterior.

## Compilar

Usa Rust 1.95 o posterior y las herramientas de compilación de tu sistema. En Windows, el destino nativo de Rust con MSVC requiere las herramientas de C++ de Visual Studio y el SDK de Windows.

```powershell
cargo build --locked -p pdfcraft
.\target\debug\pdfcraft.exe
```

El binario principal del proyecto conserva el nombre `pdfcraft.exe` en esta fase. Consulta la [guía de desarrollo](docs/development.md) para habilitar las traducciones y los modelos opcionales de OCR.

## Licencia

La base de PdfCraft se distribuye bajo [MIT](LICENSE-MIT) o [Apache 2.0](LICENSE-APACHE). La [atribución](ATTRIBUTION.md) y el [aviso](NOTICE) recogen los créditos y las licencias de los componentes incluidos.
