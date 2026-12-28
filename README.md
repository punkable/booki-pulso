# Booki Pulso y Estudio

Complementos opcionales para [Booki](https://github.com/punkable/booki) en Windows. Proyecto en desarrollo. Rama de pruebas, sin instalador público.

| Biblioteca Rust | Alcance actual |
| --- | --- |
| pulso | Política de reducción de carga para el perfil de grabación |
| estudio | Encuadre vertical y cálculo de tasa de vídeo para un tamaño objetivo |
| media | Dimensiones de salida horizontales y verticales |

Los procesos experimentales usan FFmpeg externo. Pulso captura el monitor principal de Windows con audio WASAPI opcional. Estudio admite recorte temporal, superposición y exportación. La interfaz está a cargo de Booki. Consulta la [arquitectura propuesta](docs/arquitectura.md).

## Verificación local

Con Rust estable y Cargo, desde la raíz del repositorio

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Para verificar vídeo y audio generados sin capturar el escritorio, instala FFmpeg y FFprobe, ejecuta `cargo build --workspace --locked` y después `python tests/roundtrip.py`. Las pruebas no necesitan micrófono ni acceso a documentos.

El modo de pruebas del grabador usa H.264 por CPU. La captura real crea archivos temporales de vídeo y PCM sin cifrar dentro de la carpeta de sesión. Si se interrumpe la escritura, pueden quedar archivos recuperables en .pulso. No usar con información sensible durante las pruebas. La selección de ventana, la vista previa secundaria y el ajuste automático durante la toma siguen pendientes.
