# Pulse en una llamada

## Qué medir

Una ventana visible necesita una vista previa. Una llamada minimizada necesita seguir recibiendo vídeo. Si nadie está leyendo la cámara y la ventana lleva dos segundos minimizada, Pulse cierra la webcam y libera la sesión de Windows ML. Mientras siga habilitado compartir, una aplicación que abra Pulse puede reactivar la webcam. Apagar la cámara o dejar de compartir retira ese permiso de la sesión. El micrófono tiene su propio control.

La solicitud de muestras del servicio sirve como señal de uso. Un navegador o el panel de dispositivos de Windows pueden solicitar muestras sin que haya una llamada en curso. La frecuencia del formato virtual es 30 fps. La cifra de la vista previa cuenta imágenes procesadas. En la reactivación puede verse negro mientras se abre la webcam y se carga el modelo.

## Conversión de vídeo

El panel y el productor comparten una referencia al último resultado procesado. El productor convierte BGRA a NV12 únicamente cuando el servicio lo pide. La ruta rápida de 1280 × 720 usa [yuv](https://github.com/awxkee/yuvutils-rs) con detección de CPU. Otros tamaños siguen conservando la proporción y las bandas negras de la ruta escalar. La librería de la cámara se compila por separado y solo consume NV12.

La primera comparación en CPU Linux x64 usó una imagen sintética de 1280 × 720, diez iteraciones de calentamiento y 120 mediciones por ruta en el mismo proceso. La mediana pasó de 2,96 ms a 0,22 ms y el percentil 95 de 4,55 ms a 0,70 ms. Esta prueba excluye captura, inferencia, composición, transporte y presentación. La regresión de color compara todos los bytes con una tolerancia máxima de dos niveles.

```sh
cargo test --workspace --locked --features live,pulse-wire/simd
cargo test --locked --release -p pulse-wire --features simd timing_720p -- --ignored --nocapture
```

## Referencias y decisiones

- [MediaFrameReader de Microsoft](https://learn.microsoft.com/windows/apps/develop/camera/process-media-frames-with-mediaframereader) permite recibir eventos y obtener la última muestra. El canal interno admite una notificación pendiente. El modelo descarta el fotograma de arranque y evalúa cada imagen antes de publicarla.
- [Patina](https://github.com/FedericoPicado/Patina) y la [cámara de Pulse](../camera/README.md) usan Media Foundation. Mantener un formato inicial permite comprobar clientes, reanudación y consumo antes de añadir 1080p.
- En el [foro de OBS](https://obsproject.com/forum/resources/background-removal-virtual-green-screen.1260/reviews) se comentan recortes de cara y problemas de instalación. Los informes sobre [bordes que parpadean](https://github.com/royshil/obs-backgroundremoval/issues/852) y [retraso de máscara](https://github.com/royshil/obs-backgroundremoval/issues/605) motivan probar movimiento. Pulse limita las pequeñas subidas de opacidad sobre bordes inciertos. Si el sujeto se aparta aplica la bajada completa. Queda por comparar visualmente con movimiento real.
- Las [notas de Broadcast](https://www.nvidia.com/en-us/geforce/broadcasting/broadcast-app/release-notes/) documentan correcciones de consumo en reposo y compatibilidad de cámara. Los comentarios históricos sobre gasto en reposo son cualitativos. Conviene repetir las pruebas después de actualizaciones de Windows.
- [nnnoiseless](https://docs.rs/nnnoiseless/0.5.2/nnnoiseless/struct.DenoiseState.html#method.process_frame) advierte de artefactos de arranque. La salida empieza con silencio durante el primer bloque o durante el retardo del modelo en DeepFilterNet. Al detectar una discontinuidad se descartan los datos parciales y se vuelve a silenciar el arranque. La edición completa utiliza [DeepFilterNet3](https://github.com/Rikorose/DeepFilterNet/blob/7b14b895fe7fc42cab72b4a4c1e49c982bd6404b/README.md) con sus pesos. La ligera evita cargar ese motor.
- [RoomMute](https://github.com/svaningelgem/roommute) también utiliza un cable virtual para publicar la voz en Windows. Pulse excluye esos extremos de la selección de entrada. [VB-CABLE estándar](https://vb-audio.com/Cable/) sigue siendo opcional y solo hace falta para enviar la voz a otras aplicaciones. No se modifican los dispositivos predeterminados ni se deshabilitan salidas automáticamente.

## Consumo y conexión de voz

La cámara compartida espera la notificación de un fotograma mediante [Condvar de Rust](https://doc.rust-lang.org/std/sync/struct.Condvar.html#method.wait_timeout_while). La espera de 70 ms limita el tiempo hasta revisar la cancelación cuando faltan imágenes. Una imagen nueva despierta al consumidor en cuanto se publica. Sin receptor se busca demanda cada 150 ms. Estos plazos describen el código, no mediciones de latencia de una videollamada.

Con GPU y copia local disponible se libera el vector de pesos tras crear la sesión. En MODNet ese vector contiene 25 888 640 bytes. Si falla la GPU, el cambio a CPU comprueba de nuevo tamaño y SHA-256 desde la caché sin descargar mientras la webcam está abierta. Si nunca se pudo crear la caché se conserva el vector en memoria para esa sesión. La memoria de Windows ML y del controlador se debe medir por separado.

La captura de audio conserva [WASAPI por eventos](https://learn.microsoft.com/windows/win32/coreaudio/audclnt-streamflags-xxx-constants). El [flujo de VB-Audio](https://vb-audio.com/Cable/) va de la salida de reproducción a la entrada de grabación. Pulse elige la primera internamente y muestra el nombre de la segunda. Para comparar la voz conviene seguir la [recomendación de NVIDIA](https://www.nvidia.com/en-us/geforce/broadcasting/broadcast-app/faq/) y evitar que otro dispositivo aplique el mismo filtro.

## Comprobaciones físicas pendientes

En Windows 11, registrar para cada estado el uso de CPU, GPU, memoria dedicada y memoria del proceso tras 60 segundos. Usar la misma cámara, modelo e iluminación. Repetir con la cámara apagada, vista privada visible, ventana minimizada sin cliente, cliente abierto y dos clientes. Comprobar que al terminar la última llamada se apaga el indicador físico si Pulse sigue minimizado y ninguna otra aplicación usa la webcam. Comprobar también el tiempo hasta el primer fotograma al restaurar, la desconexión de USB y la salida negra al perder la fuente. Revisar que ningún cliente haya seleccionado el dispositivo físico automáticamente.
