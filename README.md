# Pulse · por Booki

Cámara con fondo difuso o verde y micrófono con reducción de ruido para Windows 11 x64. Pulse 1.0.0 está escrito en Rust. Puedes usar los dos efectos sin NVIDIA Broadcast, sin cuenta de NVIDIA y sin instalar controladores para la vista previa.

## Probar una llamada en privado

1. En **Booki 3.1 → Ajustes → Complementos** activa Pulse y abre su pestaña para descargar el motor ligero. También puedes [descargar Pulse 1.0.0](https://github.com/punkable/booki-pulso/releases/tag/pulse-v1.0.0) y abrir **booki-pulse.exe** por separado. Utiliza una sola copia a la vez. Los sensores empiezan apagados.
2. Selecciona la cámara y pulsa **Encender cámara**. Cambia entre **Difuso suave**, **Difuso intenso** y **Fondo verde** durante la prueba. La primera vez necesitas conexión para descargar el modelo que elijas. Si cambias de modelo o de procesador, apaga primero la cámara.
3. Elige un micrófono. Con **Solo niveles** y **Probar micrófono** verás la entrada y la voz filtrada. Para oírte, detén la prueba, selecciona tus auriculares en **Destino de la voz** y pulsa **Escuchar mi voz**. La escucha comienza con volumen atenuado para reducir el riesgo de acople.
4. En Booki, **Medir voz · 3 s** comprueba si el micrófono recibe señal. **Abrir Pulse** permite comparar en directo. Los ajustes de entrada y filtro de Booki se usan como preferencias iniciales. Los cambios dentro del panel duran esa sesión.
5. Para cambiar de dispositivo, detén el canal y elige otro. Si acabas de conectar un dispositivo, detén ambos y pulsa **Actualizar lista**. Si Windows deniega el acceso, revisa **Configuración → Privacidad y seguridad** y el permiso para aplicaciones de escritorio.

## Compartir en Discord, Teams, OBS o el navegador

| Quiero | Qué hago en Pulse | Qué elijo en la otra aplicación |
| --- | --- | --- |
| Solo previsualizar | Mantengo la vista local y los medidores | Nada |
| Enviar voz | Con un cable estándar disponible, elijo **Enviar a llamadas** y confirmo | **CABLE Output** o su nombre personalizado |
| Enviar vídeo | **Activar cámara virtual** una vez, luego **Encender cámara** y **Compartir cámara Pulse** | **Pulse**, con el sufijo de cámara virtual que añada Windows |

La [cámara virtual de Pulse](camera/README.md) usa Media Foundation de Windows 11 x64. El ejecutable incorpora su propio componente de vídeo. Windows pedirá permiso de administrador al registrarlo para tu cuenta. Esto no enciende la webcam. La vista previa funciona sin registro. Pulsa **Dejar de compartir** para volver a la vista privada. En **Dispositivos** puedes quitar la cámara virtual. La recepción en aplicaciones reales está pendiente de validación.

Para la voz, **Destino de la voz → Enviar a llamadas** reutiliza un cable estándar si está listo. Si falta, puedes abrir la guía. Los medidores y la escucha por auriculares funcionan sin instalar el cable. Pulse conserva los dispositivos predeterminados y deja la salida de 16 canales fuera de los selectores.

El programa solo publica resultados procesados al compartir. Si el filtro falla, termina la salida afectada. Si faltan fotogramas recientes, la fuente entrega negro y espera imágenes válidas. Las demás aplicaciones que lean ese canal pueden recibir la misma señal. El recorte puede mostrar partes del fondo. Comprueba la imagen antes de compartir y evita elegir los dispositivos físicos en la aplicación receptora.

## Si WhatsApp solo muestra la webcam física

**Preparar para llamadas** crea la cámara virtual con salida negra para que las aplicaciones puedan enumerarla. Cada aplicación decide qué cámaras ofrece. Que Windows detecte Pulse no garantiza que aparezca en WhatsApp.

1. Si ves **Pulse** en la aplicación, elígela. Enciende la webcam desde Pulse, comprueba el recorte en privado y confirma **Compartir cámara Pulse**.
2. Si solo aparece la webcam física, deja el vídeo de la llamada apagado y abre **Dispositivos → WhatsApp solo muestra mi webcam…**. Si encendiste antes la vista privada, Pulse consulta al controlador si admite desenfoque y muestra el estado que tenía al abrirse. La consulta no cambia el controlador.
3. Apaga la cámara en Pulse para liberarla. Abre los ajustes de la cámara seleccionada desde el mismo menú. Si Windows ofrece **Efectos de estudio → Desenfoque del fondo**, actívalo y comprueba la imagen. Este ajuste puede afectar a otras aplicaciones.
4. Si la cámara carece de ese efecto, prueba los efectos propios de la aplicación o usa una que permita seleccionar Pulse. La webcam física puede mostrar el entorno sin filtrar. El micrófono se elige por separado.

[Microsoft documenta](https://learn.microsoft.com/windows/ai/studio-effects/) qué equipos admiten los efectos del sistema y por qué solo el usuario puede cambiar sus valores predeterminados. Una GPU RTX por sí sola no garantiza que estén disponibles.

[Evaluación del procesamiento en la cámara física sin Studio Effects](camera/PHYSICAL.md).

## Fluidez y luz

- **30 fps** es la opción inicial. **60 fps** intenta seleccionar 720p a 60 o 59,94 fps antes de abrir la webcam. Requiere control exclusivo para cambiar el formato. Si falla el intento se abre la misma cámara en modo compartido. Para cambiar la velocidad apaga primero la cámara.
- La insignia de GPU o CPU cuenta fotogramas procesados por segundo. **Webcam** indica el formato que declara Windows y **Salida** el que solicita el receptor. Si ves 30 en Salida, la llamada usa ese formato aunque el panel procese más imágenes. El efecto **Luz +** aclara los tonos medios de la imagen resultante en directo y conserva el verde puro.
- Las bibliotecas de las dos primeras pruebas siguen funcionando a 30 fps. Para probar la nueva salida de 60 cierra las aplicaciones que la usen, ve a **Dispositivos → Quitar cámara virtual Pulse** y activa la cámara con esta compilación. Usa una sola versión por equipo durante la prueba. Si solo quieres probar el panel, conserva tu instalación actual.

## Durante la llamada

- Si minimizas Pulse sin aplicaciones leyendo la cámara, a los dos segundos se libera la webcam. Restaurar el panel o abrir la cámara virtual previamente compartida reactiva la captura. Para impedir que una aplicación la reactive, pulsa **Dejar de compartir**. El micrófono continúa según tu selección.
- En Booki 3.1, el widget de Booki recupera su ventana de Pulse al volver a pulsarlo. Al actualizar la lista se conserva la selección de cámara y micrófono durante la sesión. Si falta un dispositivo elegido, selecciona otro explícitamente.
- En **Solo niveles**, habla durante unos segundos. La prueba te avisa si no hay señal, si es baja o si está cerca de saturar. **Ligera** incluye el filtro local de llamadas. La compilación completa añade **Equilibrada** e **Intensa**.

### Voz avanzada desde Booki

En Booki 3.1, abre **Ajustes → Pulse**. La voz ligera y la cámara funcionan sin el paquete avanzado. Para añadir los perfiles Equilibrada e Intensa, descarga **Voz avanzada** y elige el perfil antes de abrir el panel o de iniciar la voz desde el dock. El paquete contiene un ejecutable completo con los pesos de DeepFilterNet3. Booki usa un solo motor por sesión. Si eliges Ligera, arranca el ejecutable pequeño. Para probar los perfiles directamente puedes abrir la versión completa por separado con Booki cerrado.

En **Destino de la voz**, la primera opción deja los niveles en privado. La segunda, **Enviar a llamadas**, agrupa la conexión de VB-CABLE. Las demás permiten escucharte. En la aplicación de llamadas selecciona el micrófono indicado por Pulse y conserva tus auriculares habituales. Si la voz se oye metálica, prueba a desactivar el segundo filtro de ruido en la aplicación de llamadas.

Consulta las [mediciones y pruebas de consumo](lab/efficiency.md).

## Recursos y privacidad

- **Modelo · Ligero** usa [Selfie Segmentation](https://github.com/royshil/obs-backgroundremoval/tree/132e15f147504f1a07b632806c1073e368065fb6/data/models) de unos 437 KiB. **Modelo · Detallado** usa [MODNet](https://huggingface.co/Xenova/modnet) de unos 25 MiB. Cada modelo se descarga bajo demanda desde su origen y se comprueba por tamaño y SHA-256. Solo los modelos se guardan en `%LOCALAPPDATA%\Booki\Pulse\models\v1`.
- **GPU automática** pide a Windows ML una GPU DirectX para la segmentación. Se comprueba el adaptador y se intenta CPU si falla. La insignia muestra la ruta seleccionada y los fotogramas procesados por segundo. La composición del fondo se ejecuta en CPU. Se solicita vídeo de hasta 1280 × 720 a 30 o hasta 60 fps y se conserva el último resultado disponible.
- **Ligera** usa [RNNoise en Rust](https://github.com/jneem/nnnoiseless). **Equilibrada** e **Intensa** usan [DeepFilterNet3](https://github.com/Rikorose/DeepFilterNet) con atenuación limitada a 9 dB o estándar. Los perfiles locales funcionan en CPU a 48 kHz. La versión completa incluye sus pesos. NVIDIA Audio Effects es una alternativa opcional si está instalado.
- Pulse procesa las muestras en memoria. No graba a disco ni envía imágenes, audio o nombres de dispositivo al descargar modelos. El servidor que entrega un modelo recibe una solicitud HTTPS normal. Pulse no modifica proyectos ni grabaciones de Pulso o Estudio. El código anterior se conserva en [legacy](legacy/README.md).

## Compilar en Windows

Con Rust estable para Windows x64 y las herramientas de compilación de Visual Studio, ejecuta `./build-camera.ps1` en PowerShell y abre `target/release/booki-pulse.exe`. Una compilación directa sin `PULSE_CAMERA_DLL` deja disponible la vista previa privada. El script genera Pulse Ligero por defecto. Usa `./build-camera.ps1 -Quality` para incluir DeepFilterNet3. Sin características opcionales se obtiene el diagnóstico de consola.

La [prueba de integración](.github/workflows/live.yml) ejecuta los tres filtros con señales sintéticas, verifica ambos modelos con el retrato público de Grace Hopper y captura el panel Direct2D real con niveles de ejemplo. No instala dispositivos ni abre sensores. Las [mediciones de laboratorio](lab/README.md) no representan el consumo de una videollamada completa.

### Diagnóstico opcional para desarrolladores

El diagnóstico de consola admite `--check` y `--audio-plan`. La compilación con panel incluye `--probe-local` para probar el motor local con una señal artificial. No compartas la salida de `--local-inputs`, contiene los nombres de tus dispositivos. Las pruebas `--probe mic`, `--probe green` y `--probe blur` solo comprueban los SDK opcionales de NVIDIA. Un SDK ausente no bloquea los efectos locales.

### Preparación del micrófono en Windows 11 x64

Para enviar la voz a otras aplicaciones se admite **VB-CABLE estándar**, de [VB-Audio](https://www.vb-cable.com/). VB-CABLE es donationware. Se agradecen todas las contribuciones y se puede [donar o adquirir una licencia](https://vb-audio.com/Services/licensing.htm). La cámara no necesita este controlador de audio.

El [manual de VB-CABLE, página 6](https://vb-audio.com/Cable/VBCABLE_ReferenceManual.pdf) y el INF de Pack 46 describen tres dispositivos para un cable. El programa receptor debe elegir **CABLE Output** como micrófono. Pulse envía audio a **CABLE Input** y no utiliza **CABLE In 16 Ch**. VB-CABLE es compartido. Otra aplicación también podría enviar sonido al cable. No ofrece una entrada exclusiva. El nombre de Windows se puede personalizar desde las opciones avanzadas. Windows puede elegir el cable como predeterminado al instalarlo. El fabricante requiere reiniciar después de instalar o desinstalar.

El comando de solo lectura `--audio-plan` consulta las instancias de audio, incluso las desconectadas o deshabilitadas, y los dispositivos de audio activos. Solo muestra estados y cantidades del cable estándar. No guarda identificadores ni abre el micrófono.

| Estado | Decisión |
| --- | --- |
| ABSENT | No se detecta el adaptador. Booki ofrece la instalación opcional y comprueba el filtro local antes de descargar. |
| READY | Un cable y sus dos extremos activos. Reutilizar antes de considerar otra instalación. |
| REVIEW | Hay una instalación incompleta, duplicada o con nombres cambiados. No reinstalar ni enviar audio. |
| DEFAULT | El cable está predeterminado para algún uso de Windows. Revisar las rutas antes de transmitir. |
| UNKNOWN | La consulta falló. No inferir ausencia. |

El flujo de [verificación en Windows](.github/workflows/driver.yml) descarga el [paquete original](https://vb-audio.com/Cable/), valida su SHA-256, las firmas de los ejecutables y el catálogo de Microsoft. Comprueba el SYS y el INF contra el catálogo con la política de controladores de Windows. No instala, no eleva permisos y no publica el paquete. La autorización de distribución silenciosa de VB-Audio exige conservar el paquete completo, la atribución y la opción de contribuir. En entornos profesionales aplican condiciones de licencia adicionales. No incluye Voicemeeter ni los cables A+B o C+D.

En Windows 11 se pueden personalizar las etiquetas sin editar el controlador. Cuando la ruta está lista, `--cable-settings mic` abre las propiedades de **CABLE Output** para llamarlo **Pulse**. Con `--cable-settings send` se puede llamar **Pulse Link** a **CABLE Input**. Hay que mantener esos dos extremos disponibles. La opción `--cable-settings extra` abre **CABLE In 16 Ch**. Si ninguna otra aplicación lo usa, se puede desactivar en Windows y volver a habilitarlo desde `--cable-settings list`. El programa solo abre la página de ajustes y no hace cambios de sistema. Algunas aplicaciones pueden añadir el nombre del fabricante a la etiqueta. Si los datos del adaptador son ambiguos, se bloquea el envío de audio.

**Aviso sobre RTX 40.** La [revisión de paquetes para Windows](setup/README.md) identifica un problema de confianza del instalador de vídeo 0.7.6 para Ada. No lo instales para esta prueba. No hace falta instalar Broadcast.
