# Efectos locales de Pulse

Experimentos de Rust aislados del ejecutable y del instalador. Ninguna prueba abre una cámara o un micrófono. Los modelos de cámara se descargan solo para las pruebas y se verifican antes de usarse. Las compilaciones de voz incluyen los pesos de los modelos en el ejecutable experimental. Los proyectos tienen espacios de trabajo y archivos de bloqueo independientes.

## Fondo de cámara

La [prueba de Windows](../.github/workflows/camera.yml) descarga un [retrato público de Grace Hopper](https://github.com/matplotlib/matplotlib/blob/v3.10.0/lib/matplotlib/mpl-data/sample_data/grace_hopper.jpg) y una [conversión ONNX de Selfie Segmentation](https://github.com/royshil/obs-backgroundremoval/blob/132e15f147504f1a07b632806c1073e368065fb6/data/models/selfie_segmentation.onnx). Ejecuta las instrucciones de ese flujo en una carpeta temporal vacía para reproducirla. Windows usa Windows ML en CPU. Para el mismo ensayo en Linux se usa ONNX Runtime 1.23.2 y se especifica la ruta absoluta de su biblioteca oficial en la variable ORT_DYLIB_PATH.

La prueba carga el modelo una vez y mantiene los búferes de entrada, máscara y salida entre imágenes. La composición usa una máscara de 256 × 256, con fondo verde o un desenfoque a escala reducida ponderado por la cobertura del fondo. El resultado solo se entrega cuando la inferencia termina con una máscara completa y válida. Una máscara válida puede equivocarse en contornos y oclusiones. Un fondo virtual no garantiza la privacidad de la habitación.

En [esta ejecución en Windows Server](https://github.com/punkable/booki-pulso/actions/runs/52761104624), 40 repeticiones sobre una imagen fija de 1280 × 720 dieron los siguientes tiempos.

| Etapa en CPU | Mediana | Percentil 95 |
| --- | ---: | ---: |
| Solo inferencia a 256 × 256 | 3,75 ms | 5,91 ms |
| RGB a RGB con fondo verde, incluye inferencia | 6,97 ms | 8,24 ms |
| RGB a RGB con desenfoque, incluye inferencia | 8,90 ms | 13,34 ms |

El pico del conjunto de trabajo del proceso fue de 52 192 KiB. La prueba excluye captura de cámara, conversiones NV12, entrega a otras aplicaciones y carga de un juego. El resultado no predice la fluidez de videollamadas. Para Windows 11 falta implementar la [fuente de Media Foundation y el registro de cámara virtual](https://github.com/microsoft/Windows-Camera/tree/master/Samples/VirtualCamera), probar la recuperación con salida negra y verificar el consumo en reposo.

### Comparación de detalle

El ejemplo `modnet` en Linux usa la [conversión de MODNet](https://huggingface.co/Xenova/modnet/tree/fa2fa546052fba4c08921230a26cc69a333fca12/onnx) de precisión completa. Descarga `model.onnx` como `modnet.onnx` y conserva el mismo retrato como `hopper.jpg`. Desde esa carpeta ejecuta `cargo run --locked --release --manifest-path RUTA/lab/camera/Cargo.toml --example modnet`. Genera dos imágenes sobre verde, con entradas de 256 × 288 y 512 × 576. [MODNet](https://github.com/ZHKKKe/MODNet) publica modelos y código bajo Apache 2.0. [Robust Video Matting](https://github.com/PeterL1n/RobustVideoMatting) usa información entre fotogramas y publica código GPLv3. La estabilidad temporal requiere una comparación con movimiento. Antes de distribuir cualquier modelo hay que revisar la procedencia y la licencia del archivo concreto.

En una segunda máquina de pruebas, Linux con ONNX Runtime 1.23.2 y dos hilos de inferencia, la mediana fue de 4,54 ms para Selfie Segmentation y 125,09 ms y 565,34 ms para MODNet a 256 × 288 y 512 × 576. Se usaron 40 muestras del modelo ligero y 20 de cada tamaño de MODNet después del calentamiento. El resultado corresponde a esa CPU en la nube. La aceleración por GPU sigue pendiente.

## Voz sin GPU

[RNNoise en Rust](https://github.com/jneem/nnnoiseless) usa licencia BSD de tres cláusulas. [DeepFilterNet3](https://github.com/Rikorose/DeepFilterNet) publica código y pesos bajo MIT o Apache 2.0. El ensayo usa el [motor de inferencia en Rust](https://crates.io/crates/deep-filter-rt) con pesos incorporados. Los dos reciben el mismo audio mono a 48 kHz en bloques de 480 muestras. Cada corrida crea un archivo nuevo y rechaza sobrescribir uno existente.

Para reproducir en una carpeta vacía, usa FFmpeg con el sintetizador Flite y ajusta la ruta del manifiesto al repositorio.

```sh
ffmpeg -v error -f lavfi -i "flite=text='This is Pulse. Can you hear my voice clearly above the background noise? One. Two. Three.':voice=slt" -af "aresample=48000,adelay=1200,apad,atrim=duration=10" -ac 1 -ar 48000 -f f32le voice.f32
for mode in noisy rnnoise df3-soft df3
do
    cargo run --release --locked --manifest-path RUTA/lab/voice/Cargo.toml -- "$mode"
    ffmpeg -v error -f f32le -ar 48000 -ac 1 -i "$mode.f32" "$mode.wav"
done
```

La prueba superpone ruido blanco determinista a voz sintética. Informa el tiempo de procesamiento por bloque y el nivel RMS entre 0,5 y 1 segundo, cuando aún no hay voz. Reducir ruido en ese intervalo no mide la inteligibilidad, el aislamiento de voces superpuestas ni la pérdida de sílabas. Conviene probar tecleo, respiración y voz baja antes de elegir un motor predeterminado. Las pruebas no incluyen un dispositivo virtual ni una comparación directa con NVIDIA Broadcast.

En el ensayo en Linux, el nivel de la frase con ruido entre los segundos 2 y 6 era de −15,6 dBFS y el del ruido entre los segundos 8 y 9 era de −39,7 dBFS. El nivel de la frase incluye el ruido que quede. Los tiempos excluyen carga del modelo, captura, reproducción y retraso algorítmico.

| Motor | Mediana por bloque de 10 ms | Nivel durante la frase | Ruido al final |
| --- | ---: | ---: | ---: |
| RNNoise mediante nnnoiseless | 0,050 ms | −15,6 dBFS | −77,1 dBFS |
| DeepFilterNet3 con atenuación limitada a 9 dB | 0,280 ms | −20,6 dBFS | −48,7 dBFS |
| DeepFilterNet3 estándar | 0,276 ms | −24,8 dBFS | En el suelo de medición |

En el intervalo inicial RNNoise dejó −42,8 dBFS de ruido. La diferencia respecto al final hace importante probar los primeros segundos de una llamada. La prueba compensa el desfase de salida en los archivos de comparación, con 10 ms en RNNoise y 30 ms en DeepFilterNet3. Los tres perfiles también están en la compilación de Pulse con `--features quality`. La calidad en llamadas requiere pruebas con voz real y dispositivos de Windows.

## Compatibilidad y referencias

- [Getsu](https://github.com/skttr87/getsu) combina procesamiento local con el cable estándar. [Audio Forge](https://github.com/FueledByRedBull/audio-forge) ofrece controles para limitar la atenuación. Un límite evita exigir una reducción máxima a costa de la naturalidad.
- [Pattie](https://github.com/RankJay/pattie) propone crear un solo dispositivo con nombre propio. Su versión de Windows documenta un controlador con firma de prueba. La rama de Pulse no modifica la seguridad de arranque ni la comprobación de firmas.
- [OBS Background Removal](https://github.com/royshil/obs-backgroundremoval) es una opción para quien ya usa OBS. En Pulse se evalúan los modelos por separado. [Windows Studio Effects](https://learn.microsoft.com/windows/apps/develop/windows-integration/studio-effects) depende del hardware y del fabricante.
- Las [notas de NVIDIA](https://www.nvidia.com/en-us/geforce/broadcasting/broadcast-app/release-notes/) mencionan mejoras de detección de dispositivos, conservación de preferencias y suspensión por inactividad. Los comentarios públicos sobre [consumo en reposo](https://www.reddit.com/r/nvidia/comments/j6ubqe/) y [fondos en OBS](https://www.reddit.com/r/obs/comments/1j38c9s/) orientan pruebas de regresión. No constituyen mediciones de Pulse ni de versiones actuales de Broadcast.
