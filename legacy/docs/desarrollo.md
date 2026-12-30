# Desarrollo de Pulso y Estudio

## Verificación local

Con Rust estable y Cargo, desde la raíz del repositorio

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Para verificar vídeo y audio generados sin capturar el escritorio, instala FFmpeg y FFprobe, ejecuta `cargo build --workspace --locked` y después `python tests/roundtrip.py`. Las pruebas no necesitan micrófono ni acceso a documentos.

Para probar la exportación, la mezcla y el croma con material sintético ejecuta también

```sh
cargo test --locked -p booki-estudio --test montage --test precision -- --ignored
python tests/publication.py
```

La [prueba de Windows](../.github/workflows/windows.yml) usa FFmpeg verificado, comprueba los ejecutables y automatiza la ventana nativa. Envía un lote local mediante WM_DROPFILES. Antes de publicar, completa la prueba manual con el Explorador, un equipo con GPU, salida de audio, micrófono y dos monitores. Comprueba la recuperación y la exportación con un proyecto de prueba.

La prueba [de pantalla principal](../.github/workflows/screen.yml) abre una ventana verde en un escritorio desechable de Windows y comprueba los fotogramas del MP4. Solo se ejecuta en un equipo alojado por GitHub. Los vídeos y el audio temporales se eliminan sin subirlos. Comprueba la presencia de la pista de audio, no la respuesta de un altavoz o micrófono físico.

## Actualizaciones desde Booki 3

En Ajustes abre la pestaña del complemento y pulsa **Instalar** o **Actualizar**. Con el manifiesto firmado, Booki comprobará su compatibilidad y la activará al volver a abrir ese complemento. Puedes restaurar la versión anterior si está disponible. Guarda el proyecto antes de cambiar de versión. Los ajustes personales, las tomas y los proyectos quedan fuera de la instalación.

## Protocolo 1

Ambos ejecutables incluyen la licencia de las fuentes Inter. Se puede consultar con `--licenses`.

La consulta `--booki-protocol` devuelve el producto, el protocolo y la versión, por ejemplo `booki-estudio 1 0.1.0`. Mantener los comandos del protocolo permite actualizar los complementos sin distribuir otra versión del dock.

El dock inicia el proceso solo al pedir una acción. Pulso enumera dispositivos con `--devices` y mide durante cuatro segundos con `--levels` o `--listen`. La segunda opción reproduce el búfer en memoria después de dejar de capturar. Los identificadores locales se comparan por SHA-256. No publicar el resultado de la enumeración.

Durante la grabación los comandos son PAUSE, RESUME, CUT y STOP. El vídeo queda preparado para otra toma al recibir READY. La política de pérdida de cada fuente permite esperar en silencio, buscar el dispositivo predeterminado o finalizar la toma. La captura usa temporalmente PCM estéreo de 48 kHz, unos 691 MB por hora y fuente además del vídeo. Reservar espacio también para la copia final.

El exportador de línea de comandos admite una superposición y una pista de fondo al exportar un clip. Al unir dos vídeos permite fundido a negro, disolución o desplazamiento con mezcla progresiva del audio a 30 fps de vídeo. Las dos operaciones se hacen por separado en esta versión. Los avisos de interfaz se generan localmente y no se mezclan en el vídeo.
