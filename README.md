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

## Protocolo experimental

El dock inicia el proceso solo al pedir una acción. Pulso enumera dispositivos con `--devices` y mide durante cuatro segundos con `--levels` o `--listen`. La segunda opción reproduce el búfer en memoria después de dejar de capturar. Los identificadores locales se comparan por SHA-256. No publicar el resultado de la enumeración.

Durante la grabación los comandos son PAUSE, RESUME, CUT y STOP. El vídeo queda preparado para otra toma al recibir READY. La política de pérdida de cada fuente permite esperar en silencio, buscar el dispositivo predeterminado o finalizar la toma. La captura usa temporalmente PCM estéreo de 48 kHz, unos 691 MB por hora y fuente además del vídeo. Reservar espacio también para la copia final.

Estudio admite una superposición y una pista de fondo al exportar un clip. Al unir dos vídeos permite fundido a negro, disolución o desplazamiento con mezcla progresiva del audio a 30 fps de vídeo. Las dos operaciones se hacen por separado en esta versión. Los avisos de interfaz se generan localmente y no se mezclan en el vídeo.
