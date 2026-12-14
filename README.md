# PDF-MATs

Aplicación de escritorio para leer, organizar e imprimir PDF en una copiadora. Está basada en [PdfCraft](https://github.com/storytold/pdfcraft), del equipo de ArtCraft y sus colaboradores, y usa Rust con egui.

## Fase 1

- Cinta plegable con pestañas para organizar páginas, comentar, editar, convertir, rellenar formularios, proteger, firmar, escanear e imprimir.
- Español como idioma inicial en el escritorio cuando se incluyen los catálogos de traducción.
- Diálogo de impresión con rango, escala, orientación y modo de composición. La vista previa indica el tamaño de papel y las páginas incluidas en cada hoja.
- Integración con el diálogo del controlador en Windows mediante el motor de impresión de PdfCraft.

## Composiciones de Pablito Leans

En **Imprimir**, elige el diseño y revisa la composición antes de imprimir o guardar como PDF.

- **DNI** coloca ambas caras en una hoja, al 100 % o al 195 %. Selecciona las páginas consecutivas de cada par y recorta el fondo si el escaneo ocupa una página más grande que la tarjeta.
- **Repetir a medida fija** ajusta cada original proporcionalmente al ancho y alto indicados en milímetros. Con 0 copias se llena una hoja por original. Un número fijo continúa en hojas adicionales si hace falta.

Las composiciones usan un margen de 10 mm y una separación de 3 mm, igual que en la herramienta original. La captura y edición de fotos y el montaje en tramos de plóter corresponden a entregas posteriores. [Pablito Leans](https://github.com/dppablito4-oss/pablito-leans)

## Compilar

Usa Rust 1.95 o posterior y las herramientas de compilación de tu sistema. En Windows, el destino nativo de Rust con MSVC requiere las herramientas de C++ de Visual Studio y el SDK de Windows.

```powershell
$catalogo = Join-Path (Get-Location) 'target\craft-i18n'
$revision = (Get-Content craft-i18n.rev -Raw).Trim()
git init $catalogo
git -C $catalogo fetch --depth 1 https://github.com/storytold/craft-i18n.git $revision
git -C $catalogo checkout --detach FETCH_HEAD
$env:CRAFT_I18N_DIR = $catalogo
$env:CRAFT_I18N_REQUIRED = '1'
cargo build --release --locked -p pdfcraft
.\target\release\pdfcraft.exe
```

Consulta la [guía de desarrollo](docs/development.md) para habilitar los modelos opcionales de OCR.

## Preparar la conexión con una IA local

PDF-MATs ya incluye un servidor MCP en el ejecutable independiente `pdfcraft-cli`. Un cliente MCP compatible puede iniciarlo por entrada y salida estándar; no se inicia automáticamente y no instala un modelo de IA. Compila el cliente con:

```powershell
cargo build --release --locked -p pdfcraft-cli
```

Por ejemplo, una vez creadas las carpetas `C:\PDF-MATs\documentos` y `C:\PDF-MATs\salida`, la configuración del cliente puede apuntar al ejecutable compilado y limitar sus archivos de entrada y salida:

```json
{
  "mcpServers": {
    "pdf-mats": {
      "command": "C:\\ruta\\a\\PDF-MATs\\target\\release\\pdfcraft-cli.exe",
      "args": ["mcp", "--headless", "--compact", "--automation-read-root", "C:\\PDF-MATs\\documentos", "--automation-write-root", "C:\\PDF-MATs\\salida"]
    }
  }
}
```

El modo `--compact` anuncia 17 herramientas en esta sesión independiente. Usa `tool_search` para descubrir otras por nombre o categoría y `tool_call` para ejecutarlas. Si tu cliente necesita el catálogo completo desde el inicio, quita `--compact`.

Para PDF largos, abre el documento una vez con `doc_open` y reutiliza su identificador. Solicita solo las páginas necesarias con `text_extract` o el recurso `pdfcraft://doc/{doc}/page/{page}/text`. La primera página es la 1. Para inspección visual usa `render_preview` con `max_side` en lugar de transferir la página completa a alta resolución.

Sustituye la ruta del ejecutable por la de tu instalación. Este ejemplo abre una sesión independiente, no controla la ventana que ya tengas abierta. La integración con un modelo local y su cliente MCP se configura aparte; consulta [la documentación de MCP](docs/mcp.md) para conocer las herramientas y los modos disponibles.

## Licencia

La base de PdfCraft se distribuye bajo [MIT](LICENSE-MIT) o [Apache 2.0](LICENSE-APACHE). La [atribución](ATTRIBUTION.md) y el [aviso](NOTICE) recogen los créditos y las licencias de los componentes incluidos.
