# Pulse · Booki

Prototipo de efectos locales con tecnología NVIDIA Maxine para Windows 11 x64 y GeForce RTX 40. Esta rama permite probar el motor con señales sintéticas. Aún no crea una cámara ni un micrófono virtual. No hace falta entregar el directorio de NVIDIA Broadcast, una grabación ni un registro de tu PC.

## Probar los motores

1. Revisa el controlador y los requisitos de [NVIDIA](https://www.nvidia.com/en-us/geforce/broadcasting/broadcast-sdk/resources/). Elige la familia RTX 40 (Ada) para Audio Effects o Video Effects según lo que quieras probar. Usa el instalador oficial y su carpeta predeterminada. Ningún modelo ni biblioteca de NVIDIA se incluye en este repositorio.
2. Compila con Rust estable en Windows x64 mediante `cargo build --release --locked`. En PowerShell, desde el repositorio, ejecuta `./target/release/booki-pulse.exe --check`. Comprueba los archivos y la presencia de dispositivos sin abrir los sensores ni cargar modelos. Una detección positiva no garantiza que el controlador sea compatible.
3. Prueba cada motor por separado. Cada proceso sale tras la prueba para liberar sus recursos.

| Comando del ejecutable | Qué prueba |
| --- | --- |
| `--probe mic` | Supresión de ruido de NVIDIA a 48 kHz con impulsos de prueba |
| `--probe green` | Segmentación en GPU y composición sobre verde en Rust a 720p |
| `--probe blur` | Segmentación y desenfoque de fondo en GPU a 720p |

La salida muestra memoria privada y conjunto de trabajo del proceso en KiB antes y después de cargar el modelo y tras procesar la señal. No son medidas de VRAM ni una comparación de calidad con Broadcast. Los códigos de fallo omiten rutas y nombres de dispositivos. No hay grabación, telemetría ni instalación de controladores.

## Alcance y compatibilidad

Solo se compila Pulse. El grabador y Estudio se conservan en [legacy](legacy/README.md) como referencia de la alfa anterior. No se importan perfiles ni se limpian proyectos, grabaciones o cachés previos. El protocolo `booki-pulse 2` es independiente del grabador y no acepta sus comandos.

Para que otras aplicaciones puedan recibir los efectos hacen falta una [fuente Media Foundation de cámara virtual](https://learn.microsoft.com/windows/win32/api/mfvirtualcamera/nf-mfvirtualcamera-mfcreatevirtualcamera) y una ruta de audio virtual compatible con Windows. No cambies el dispositivo predeterminado ni desactives la verificación de controladores para esta prueba.

## Referencias

- [NVIDIA Audio Effects](https://docs.nvidia.com/deeplearning/maxine/audio-effects-sdk/index.html)
- [NVIDIA Video Effects](https://docs.nvidia.com/deeplearning/maxine/vfx-sdk-programming-guide/index.html)
- [NvCVImage](https://docs.nvidia.com/deeplearning/maxine/nvcvimage-api-guide/index.html)
- [Licencia del SDK de NVIDIA Maxine](https://developer.nvidia.com/maxine-sdk-license)

Antes de distribuir hay que verificar las condiciones y la atribución de las versiones instaladas. NVIDIA Broadcast y los SDK son productos de NVIDIA. Pulse es un proyecto independiente.
