<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/firma-oscuro.svg"/>
    <img src="assets/brand/firma.svg" width="340" alt="Pulso · Vídeo por Booki"/>
  </picture>
</h1>

Graba desde el dock de [Booki](https://github.com/punkable/booki) y monta tus tomas con **Estudio**. Los dos complementos de Windows se pueden activar por separado.

> Prueba de **Pulso y Estudio 0.1.0** para Booki 3.0, protocolo 1. La compilación conjunta incluye los dos ejecutables de prueba. Aún no hay una versión pública firmada.

[Notas de la primera versión](docs/0.1.0.md)

## Una sesión de prueba

1. En la compilación conjunta de Booki, abre **Ajustes → Complementos**. Activa Pulso o Estudio y acepta la instalación de FFmpeg si hace falta.
2. En **Pulso**, selecciona la salida del PC, activa el micrófono si lo necesitas y comprueba los niveles. Puedes confirmar la captura de la pantalla principal o elegir una ventana visible. Para juegos prueba el modo sin bordes.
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

## Dos pantallas

Con el escritorio extendido, el monitor con flecha mueve los mandos sin cambiar la fuente. Pulso muestra tiempo activo, número de toma, perfil y niveles de audio. La miniatura es una muestra de la pantalla principal en memoria, independiente de la codificación. Se actualiza hasta cuatro veces por segundo durante la grabación. Puedes desactivarla en Pulso. Los FPS son los configurados.

## Capas en Estudio

Elige formato y resolución en Estudio antes de abrir **Línea de tiempo**. Cada vídeo importado empieza en una pista nueva. Al dividirlo, ambos fragmentos permanecen en la misma pista. Arrastra el fragmento a otra fila para cambiarlo de pista. Se admite un máximo de 48 fragmentos y se evitan los solapamientos en una misma fila. El segundo aparece en una esquina. Usa el menú contextual para alternar entre la esquina y el cuadro completo o cambiar el orden de composición.

- Arrastra la cabecera del clip para moverlo o uno de sus bordes para recortarlo.
- Arrastra la onda hacia abajo para reducir el volumen y hacia arriba para subirlo. El clic derecho permite separar el audio, reducir ruido, mejorar la voz o escuchar los primeros cuatro segundos de esa pista. La escucha sale por el dispositivo predeterminado y puede entrar en una grabación del PC.
- Ctrl+Z deshace y Ctrl+Y rehace. La rueda recorre las capas. Exporta a un MP4 nuevo antes de cerrar.

Usa **Espacio** para reproducir o pausar y las flechas para avanzar fotograma a fotograma. En **Animar → Curva** arrastra los dos controles en vertical para ajustar la interpolación entre claves. Los tiempos de control están fijos a un tercio y dos tercios del intervalo.

**Guardar como** crea una versión del proyecto con referencias a los originales. Elige la frecuencia del autoguardado en Booki. Las recuperaciones, la caché y la distribución de paneles se mantienen en el perfil local.

Para probar los mandos sin capturar el escritorio ni tus dispositivos, elige **Ensayar con Pulso** en los ajustes. El ensayo escribe vídeos de prueba con imagen y sonido sintéticos. En Estudio abre **Tomas** para elegir qué añadir al final de la pista principal. La biblioteca lee la carpeta de grabación configurada y prepara miniaturas por páginas.

## Verificación local

Con Rust estable y Cargo, desde la raíz del repositorio

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Para verificar vídeo y audio generados sin capturar el escritorio, instala FFmpeg y FFprobe, ejecuta `cargo build --workspace --locked` y después `python tests/roundtrip.py`. Las pruebas no necesitan micrófono ni acceso a documentos.

El modo de pruebas del grabador usa H.264 por CPU. La captura real crea archivos temporales de vídeo y PCM sin cifrar dentro de la carpeta de sesión. Si se interrumpe la escritura, pueden quedar archivos recuperables en .pulso. No usar con información sensible durante las pruebas. Por defecto la captura de ventana usa GDI y puede dar una imagen negra en juegos con presentación exclusiva o contenido protegido. No cambia a la pantalla completa si pierde la ventana. Si FFmpeg admite la selección explícita por identificador, puedes probar Windows Graphics Capture desde el selector. La miniatura del selector la proporciona Windows y puede diferir del resultado grabado. La vista previa del segundo monitor se reserva para la captura de pantalla. El ajuste automático durante la toma sigue pendiente.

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

## Actualizaciones desde Booki 3

En Ajustes abre la pestaña del complemento y pulsa **Instalar** o **Actualizar**. Cuando haya una versión estable firmada, Booki comprobará su compatibilidad y la activará al volver a abrir ese complemento. Puedes restaurar la versión anterior si está disponible. Guarda el proyecto antes de cambiar de versión. Los ajustes personales, las tomas y los proyectos quedan fuera de la instalación.

## Protocolo 1

La consulta `--booki-protocol` devuelve el producto, el protocolo y la versión, por ejemplo `booki-estudio 1 0.1.0`. Mantener los comandos del protocolo permite actualizar los complementos sin distribuir otra versión del dock.

El dock inicia el proceso solo al pedir una acción. Pulso enumera dispositivos con `--devices` y mide durante cuatro segundos con `--levels` o `--listen`. La segunda opción reproduce el búfer en memoria después de dejar de capturar. Los identificadores locales se comparan por SHA-256. No publicar el resultado de la enumeración.

Durante la grabación los comandos son PAUSE, RESUME, CUT y STOP. El vídeo queda preparado para otra toma al recibir READY. La política de pérdida de cada fuente permite esperar en silencio, buscar el dispositivo predeterminado o finalizar la toma. La captura usa temporalmente PCM estéreo de 48 kHz, unos 691 MB por hora y fuente además del vídeo. Reservar espacio también para la copia final.

El exportador de línea de comandos admite una superposición y una pista de fondo al exportar un clip. Al unir dos vídeos permite fundido a negro, disolución o desplazamiento con mezcla progresiva del audio a 30 fps de vídeo. Las dos operaciones se hacen por separado en esta versión. Los avisos de interfaz se generan localmente y no se mezclan en el vídeo.


## Trabajar en la línea de tiempo

Añade un vídeo con Ctrl+I. Espacio reproduce o pausa y un clic en la regla cambia de posición. La vista previa se prepara por bloques en memoria con audio estéreo. Al pausar y desplazarte se calcula un solo fotograma. El botón de fps del visor alterna entre 30 y 60 para la edición y el MP4. Cambiar a 60 con una fuente de 30 no crea detalle de movimiento adicional.

Guarda una versión nueva con Ctrl+S y vuelve a abrirla con Ctrl+O. El proyecto `.pulso` necesita los originales. Usa rutas relativas para archivos dentro de su carpeta y puede contener rutas absolutas para el resto. Revísalo antes de compartirlo. Exportar un vídeo no guarda el proyecto.

En Booki, abre Estudio para elegir el intervalo de autoguardado o apagarlo antes de iniciar el editor. El valor inicial es 60 segundos. Estudio conserva los 30 últimos autoguardados locales en `%LOCALAPPDATA%/Booki/Estudio/recovery`. **Espacio** permite revisar tamaños y borrar la caché de ondas por separado. Desactivar el autoguardado conserva las copias existentes.

Pulso y Estudio comparten la preferencia de codificación H.264. CPU es el valor inicial. El modo automático comprueba NVIDIA, Intel y AMD con un fotograma sintético antes de usar CPU si no hay un codificador disponible. Al elegir CPU también se desactiva la decodificación acelerada de vídeo. Direct2D mantiene su propia selección de dispositivo para la interfaz.


## Controles del montaje

El panel izquierdo permite elegir una capa. El inspector muestra sus propiedades de audio o vídeo. Desliza el separador bajo el visor para cambiar su tamaño. Usa Ctrl y la rueda para ampliar alrededor del cursor de reproducción. El imán acerca los bordes al cursor y a las otras capas. Con **Visor** en Auto, si la preparación se retrasa dos bloques seguidos, el visor puede disminuir primero su resolución, luego pasar de 60 a 30 fps y, si es necesario, a 24 fps.

**Recientes** conserva hasta diez rutas en el archivo local `recent.json` de Estudio. Puedes olvidar la lista sin eliminar el material. **Espacio** calcula las tomas reconocidas en la carpeta actual y limita la caché a 2 048 formas de onda de 2 KiB. Las miniaturas del editor se quedan en memoria.

También hay opciones de codificación H.265 y AV1 por hardware. Si ninguna GPU supera la prueba inicial de ese formato, se vuelve a H.264 por CPU. La disponibilidad depende del equipo, sus controladores y la compilación de FFmpeg.

## Edición por fotogramas

Pulsa el botón de detalle junto al zoom para ver las miniaturas del tramo visible a la cadencia del proyecto. Las flechas avanzan o retroceden un fotograma. Puedes arrastrar el cursor en la regla y usar Mayús para mover un clip en el nivel de detalle máximo.

| Acción | Atajo |
| --- | --- |
| Dividir la capa en dos fragmentos con el audio unido | Ctrl+B |
| Separar el audio en otra capa | Ctrl+D |
| Quitar la selección sin desplazar otras capas | Supr |
| Eliminar ese intervalo de todas las capas y cerrar el hueco tras confirmar | Mayús+Supr |
| Alternar marca y recorrer marcas | M, [ y ] |
| Duplicar el fragmento | Ctrl+Mayús+D |
| Recortar el inicio o el final hasta el cursor | Ctrl+Q o Ctrl+E |
| Ampliar el visor y volver al montaje | F y Esc |
| Añadir o editar un subtítulo local | Ctrl+T |

Elige **Animar** sobre una capa de vídeo para interpolar escala, posición y opacidad entre claves. Las marcas, los subtítulos y las claves forman parte del proyecto. El menú de subtítulos importa y guarda SRT. Activa **Incrustar subtítulos en el MP4** en ese menú para hacerlos permanentes en el vídeo. Al cortar una frase se ajustan los tiempos de las capas, las marcas y los subtítulos posteriores. Cada fragmento admite dieciséis claves.

Arrastra los separadores o intercambia los paneles laterales en la barra superior. La distribución se recuerda en el archivo local de Estudio `workspace.json` y se puede restaurar sin modificar el proyecto.


### Sincronizar imagen y sonido

- Arrastra la regla para recorrer el montaje. Con el zoom de fotograma también puedes recorrer las miniaturas. La línea vertical marca el inicio del fotograma. Usa las flechas izquierda y derecha para avanzar de uno en uno. Mantén Mayús para mover un vídeo al máximo de zoom.
- Importa vídeo o audio con Ctrl+I. WAV, FLAC, MP3, M4A, AAC, Ogg y Opus entran en una pista nueva a partir del cursor. El montaje admite hasta 48 fragmentos en total. Para exportar a MP4 incluye al menos un vídeo.
- Superpón filas sin que se desplacen entre sí. Las pistas de vídeo con número mayor se dibujan delante de las de número menor. Las pistas de sonido se suman con independencia de su orden. La letra M silencia todos los fragmentos de audio de la fila y afecta a la exportación. S aísla la escucha en el visor hasta que vuelvas a pulsarlo o cambies la estructura del montaje.
- Arrastra el borde de una toma para recortar y la onda para ajustar el volumen. Al mover un audio independiente, mantén Alt para evitar el imán. Ctrl+← y Ctrl+→ desplazan la selección un milisegundo si solo contiene audio o un fotograma si tiene imagen.
- Al acercarte a diez segundos visibles o menos, Estudio calcula ocho picos por milisegundo a partir de ambos canales a 48 kHz. La altura de la onda se comprime visualmente para hacer visibles los sonidos suaves. Esta visualización no cambia la mezcla. El procesado de voz y el limitador pueden modificar el nivel al mezclar.

### Pantalla y reproducción

Estudio se abre maximizado. F11 ocupa el monitor actual y vuelve a la ventana anterior. F amplía solo el visor. El espacio de trabajo ajusta los paneles y el tamaño de la interfaz al monitor. En la barra superior de los espacios amplios, pulsa **Visor** para alternar entre Auto, 60, 30 y 24 fps. Es una preferencia local. Auto empieza a la cadencia del proyecto. Ante dos bloques lentos reduce primero la resolución del visor y después la cadencia si hace falta. Con halo a 60 fps usa directamente 640 × 360 para la reproducción. El contador indica los fotogramas distintos presentados por segundo junto al lado corto de la vista previa. Puede quedar por debajo del objetivo.

Direct2D compone la interfaz sobre D3D11 o usa WARP si falla la GPU. FFmpeg puede usar el decodificador del equipo para bloques largos con un máximo de dos capas de vídeo. La composición de filtros y el traslado de fotogramas siguen usando CPU y memoria. En el visor amplio se usan hasta 960 × 540 durante la reproducción. La descodificación continua reutiliza el mismo proceso en tramos de hasta seis segundos y adelanta bloques de 200 ms a 30 o 60 fps. Para montajes complejos o si falla el proceso hay una ruta alternativa a 480 × 270. Los proyectos verticales intercambian el ancho y el alto. Al pausar en una ventana amplia o en el visor ampliado se solicita una imagen de hasta 1280 × 720, también en vertical. La exportación conserva los fps y la resolución del proyecto.

### Tomas y acabado

En **Tomas**, pulsa la estrella de la selección para guardar una favorita en este equipo. Filtra por sesión o busca por nombre, fecha o número. Arrastra una toma a la secuencia para superponerla como capa nueva. Alterna entre orden por fecha y por nombre. Elige con las flechas y confirma con Intro o con **Añadir al montaje**. La biblioteca mantiene las miniaturas recientes en memoria mientras está abierta.

Selecciona un fragmento de vídeo para elegir su entrada o arrastra una transición sobre un vídeo de la secuencia. En una ventana estrecha, abre **Entrada**. El fundido parte de negro. Al disolver o deslizar sobre un corte contiguo se mantiene el último fotograma del clip anterior. La duración elegida se limita al fragmento. El audio conserva su posición. Pulsa **Ver desde el corte** para revisar la unión.

Pulsa **C** para entrar en **Color**. Elige un aspecto o importa una LUT 3D .cube de dominio normalizado. La tabla se remuestrea a 17 puntos por eje y queda en el proyecto. Arrastra para modificar luz, contraste, temperatura, saturación, sombras, luces o el tono medio de cada canal. El clic derecho restablece un control. **Comparar color** suspende los cambios cromáticos en el visor y mantiene el grano, la viñeta y el halo. **Reiniciar** también elimina esa textura. Puedes deshacer la operación.

En **Texto**, ajusta la tipografía, el tamaño y la altura de los subtítulos. Además de texto fijo puedes elegir un fundido o resaltar palabras. Énfasis estima los tiempos dentro de cada frase, con un máximo de 24 palabras y al menos 100 ms por palabra. Las frases más densas se muestran fijas. Activa **Incluir en MP4** para incrustarlos. El SRT conserva texto y tiempos. La textura de grano afecta a la imagen completa antes de aplicar los subtítulos y funciona también sin texto. El proyecto guarda estos ajustes. Para volver a versiones anteriores del editor conserva aparte el archivo original.

### Editar desde el visor

Selecciona un vídeo y pulsa **Animar**. Arrastra el centro para moverlo, una esquina para cambiar la escala o el mando circular para girar el fragmento completo. El contorno responde al arrastre. Al soltar se recalcula la imagen. Esc cancela el gesto. El control de interpolación alterna entre lineal, acelerar, frenar y suavizar para todas las claves del fragmento.

### Transcribir con OpenCode Go

Abre Estudio desde Booki, selecciona un clip con sonido y elige **Texto → Transcribir**. Divide primero el clip si quieres compartir solo una parte. La confirmación muestra el intervalo del archivo original y cuántas solicitudes pueden consumir cuota. Estudio procesa hasta diez minutos y envía a Booki únicamente el audio mono de ese intervalo en bloques de hasta 30 segundos. La clave permanece en Booki. Antes de enviar cada bloque, Booki comprueba que el catálogo de Go anuncia compatibilidad con WAV, cero retención y exclusión del entrenamiento para MiMo v2.6 Flash.

Esc detiene los siguientes envíos y descarta la respuesta en curso. No puede retirar el audio ya enviado. Revisa la muestra de texto antes de aceptar. Se reemplazan los subtítulos del intervalo elegido y puedes deshacer con Ctrl+Z. Revisa tiempos y palabras, especialmente entre bloques. La importación, la edición y la exportación de SRT funcionan en local.

### Voz en el equipo

La opción **Subtítulos → Transcribir este clip en el equipo** requiere una instalación de [whisper.cpp](https://github.com/ggml-org/whisper.cpp) y pesos multilingües. En el entorno de Booki, define `BOOKI_WHISPER_CLI` con la ruta absoluta de un `whisper-cli.exe` de confianza y `BOOKI_WHISPER_MODEL` con la del modelo local. Reinicia Booki después de configurarlas. El proyecto nunca elige un ejecutable. El modelo se carga únicamente al pedir una transcripción.

La transcripción usa el tramo de audio original seleccionado, sin efectos. Tras confirmarla se prepara un WAV mono temporal y se importa el SRT con el desfase del clip. Al terminar se eliminan los temporales. Si el proceso se interrumpe, pueden quedar archivos en la carpeta temporal del equipo. El resultado reemplaza la lista de subtítulos del proyecto y se puede deshacer.

Las fuentes Booki Text y Booki Display utilizadas por ambos complementos conservan su [licencia OFL](ui/fonts/OFL.txt).
