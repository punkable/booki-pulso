<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/firma-oscuro.svg"/>
    <img src="assets/brand/firma.svg" width="340" alt="Pulso · Vídeo por Booki"/>
  </picture>
</h1>

Graba desde el dock de [Booki](https://github.com/punkable/booki) y monta tus tomas con **Estudio**. Los dos complementos de Windows se pueden activar por separado.

> Rama experimental. No hay versión pública ni instalador independiente.

## Una sesión de prueba

1. En la compilación conjunta de Booki, abre **Ajustes → Complementos**. Activa Pulso o Estudio y acepta la instalación de FFmpeg si hace falta.
2. En **Pulso**, selecciona la salida del PC, activa el micrófono si lo necesitas y comprueba los niveles. Se captura la pantalla principal completa.
3. Confirma la grabación. Usa **Pausar** para continuar en el mismo vídeo, **Cortar** para cerrar una toma y **Detener** para terminar la sesión.
4. En **Estudio**, elige horizontal o vertical y exporta a un archivo nuevo. Una transición pide dos vídeos. Con un solo vídeo puedes añadir una superposición y música local.
5. Para acortar pausas, el análisis local identifica intervalos de silencio. El motor admite conservar márgenes de voz y volver a exportar sin tocar el original.

| Componente | Trabajo |
| --- | --- |
| Booki | Widget, paneles, controles y preferencias |
| Pulso | Captura, audio, pausas y tomas |
| Estudio | Encuadre, capas, mezcla, transiciones y exportación |
| Media | Resoluciones y escritura de archivos sin sobrescritura |

[Arquitectura propuesta](docs/arquitectura.md)

## Verificación local

Con Rust estable y Cargo, desde la raíz del repositorio

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Para verificar vídeo y audio generados sin capturar el escritorio, instala FFmpeg y FFprobe, ejecuta `cargo build --workspace --locked` y después `python tests/roundtrip.py`. Las pruebas no necesitan micrófono ni acceso a documentos.

El modo de pruebas del grabador usa H.264 por CPU. La captura real crea archivos temporales de vídeo y PCM sin cifrar dentro de la carpeta de sesión. Si se interrumpe la escritura, pueden quedar archivos recuperables en .pulso. No usar con información sensible durante las pruebas. La selección de ventana, la vista previa secundaria y el ajuste automático durante la toma siguen pendientes.

## Del dock a Estudio

![Diseño del acceso, el modo Pulso y los mandos durante la toma](assets/brand/modo.png)

Fija **Pulso** una sola vez desde la galería de widgets o desde cualquiera de los dos complementos. El capibara cambia el dock de modo sin iniciar la captura. El fondo y las esquinas siguen los ajustes del dock.

- **Círculo rojo** abre la preparación de la toma. Revisa la pantalla, la visibilidad de Booki y las fuentes de audio antes de confirmar.
- **Claqueta** abre Estudio. Cada complemento se muestra solo si está habilitado.
- **Pausa** conserva el vídeo y cambia a reanudar. **Tijeras** cierra la toma y deja preparada la siguiente. **Cuadrado rojo** finaliza la sesión.
- **Cuadrícula** vuelve a tus aplicaciones sin detener la toma. Pulsa el widget para recuperar los controles.

Cada sesión tiene su carpeta y una toma numerada por archivo. Puedes agrupar las sesiones por mes. Cuando reanudas una toma, Pulso añade un capítulo al MP4 si FFprobe puede medir los segmentos. Los reproductores compatibles permiten saltar a cada reanudación.

Estudio detecta hasta 48 pausas de al menos 1,5 segundos y deja 250 ms a cada lado. Revisa la selección antes de exportar una copia. Si confirmas el envío a OpenCode, el asistente recibe únicamente los intervalos en milisegundos. El análisis local funciona sin conexión.

[Identidad e iconos de Pulso](assets/brand/Identidad.md)

## Protocolo experimental

El dock inicia el proceso solo al pedir una acción. Pulso enumera dispositivos con `--devices` y mide durante cuatro segundos con `--levels` o `--listen`. La segunda opción reproduce el búfer en memoria después de dejar de capturar. Los identificadores locales se comparan por SHA-256. No publicar el resultado de la enumeración.

Durante la grabación los comandos son PAUSE, RESUME, CUT y STOP. El vídeo queda preparado para otra toma al recibir READY. La política de pérdida de cada fuente permite esperar en silencio, buscar el dispositivo predeterminado o finalizar la toma. La captura usa temporalmente PCM estéreo de 48 kHz, unos 691 MB por hora y fuente además del vídeo. Reservar espacio también para la copia final.

Estudio admite una superposición y una pista de fondo al exportar un clip. Al unir dos vídeos permite fundido a negro, disolución o desplazamiento con mezcla progresiva del audio a 30 fps de vídeo. Las dos operaciones se hacen por separado en esta versión. Los avisos de interfaz se generan localmente y no se mezclan en el vídeo.
