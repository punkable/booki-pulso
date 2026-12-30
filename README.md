# Pulse · Booki

Complemento experimental de voz y cámara para Windows 11 x64. El prototipo de voz usa NVIDIA Audio Effects en GeForce RTX 40. La [prueba de cámara local](lab/README.md) usa Windows ML en CPU. Ninguna de las dos rutas necesita la aplicación NVIDIA Broadcast. La cámara virtual para videollamadas sigue pendiente.

## En la vista previa de Booki

La integración se prueba en la [rama de Booki](https://github.com/punkable/booki/tree/feature/pulse-rtx) con un ejecutable de Pulse verificado. El canal estable aún no incluye esta pantalla.

1. Abre **Ajustes → Pulse** y elige el micrófono de Windows, el de comunicaciones o una entrada concreta. La elección se guarda solo para Pulse. Comprueba el nombre que figura debajo del selector. Si desconectas un dispositivo, actualiza la lista antes de usar otro.
2. **Probar 3 s** mide el pico de entrada y avisa si hay silencio o saturación. La prueba usa el micrófono, sin guardar ni reproducir audio. Ajusta la supresión de ruido en el selector.
3. Para enviar voz a otra aplicación, revisa Audio Effects y, después, VB-CABLE. Una instalación requiere confirmación y permisos de Windows. Revisa los [efectos sobre tus dispositivos de sonido](setup/README.md) antes de aceptar.
4. Confirma **Enviar voz filtrada** solo cuando quieras compartir audio. Selecciona **CABLE Output** en la aplicación receptora. Puedes detener la transmisión en Pulse. El cable es compartido y cualquier aplicación que lo escuche puede recibir tu voz. Si falla el filtro, Pulse deja de transmitir. No garantiza silencio de otras aplicaciones que envíen audio al mismo cable.

La integración de audio en vivo necesita validación en una RTX física. Las pruebas automatizadas comprueban los paquetes, el protocolo y la interfaz. No ejecutan los instaladores ni abren sensores.

## Probar los motores

1. Revisa el controlador y los requisitos de [NVIDIA](https://www.nvidia.com/en-us/geforce/broadcasting/broadcast-sdk/resources/). Para la voz, elige Audio Effects para RTX 40 (Ada) y la carpeta predeterminada. El [instalador de vídeo 0.7.6 para Ada está bloqueado](setup/README.md). Las pruebas de vídeo requieren un entorno de desarrollo con bibliotecas de confianza. Ningún modelo ni biblioteca de NVIDIA se incluye en este repositorio.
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

## Dispositivos de Windows

El diagnóstico `--check` muestra si encuentra el archivo del puente oficial de Broadcast en la ruta habitual (`BROADCAST_BRIDGE_FILE`) y una entrada de audio activa con el nombre de Broadcast (`BROADCAST_MIC`). Son indicios independientes. No se ejecuta el puente, no se conecta al servidor ni se consulta la configuración de Broadcast. Un 1 no garantiza que el efecto esté activo. `MIC` solo indica que hay un dispositivo de captura predeterminado. `AUDIO_UNKNOWN` indica que falló la consulta.

- [Broadcast 2.2](https://www.nvidia.com/en-us/geforce/guides/broadcast-app-setup-guide/) ofrece control local por MCP con la aplicación en ejecución. NVIDIA documenta ajustes de efectos y selección de dispositivos. No documenta una entrada para entregar al micrófono virtual muestras arbitrarias procesadas por Pulse. El control remoto tampoco garantiza silencio si Broadcast pierde el efecto.
- El motor independiente usa los SDK de NVIDIA directamente. Para un dispositivo de captura de audio disponible en todo Windows se necesita una ruta de audio instalada. Un [controlador nuevo de modo kernel](https://learn.microsoft.com/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-) necesita firma para distribuirse en Windows 11. No se extraen controladores de Broadcast.
- El objetivo de privacidad para las salidas propias es silenciar u ocultar el canal afectado cuando el motor falle. Solo podrá volver a emitir al recibir datos procesados válidos. El diagnóstico todavía no implementa una cámara virtual ni la reconexión automática.

### Experimento opcional de desarrollo

La transmisión queda fuera de la compilación por defecto. La vista previa de Booki usa la característica opcional `vb-cable`. El comando `--local-inputs` muestra nombres de dispositivos en este equipo. No compartas ese listado. Solo si ya dispones de [VB-CABLE](https://vb-audio.com/Cable/) y Audio Effects, puedes compilar desde el código con `cargo run --locked --release --features vb-cable -- --live-mic`. No instala ni distribuye controladores. Revisa la entrada que muestra la consola local. Solo tras escribir `PULSE` se abre ese dispositivo y se dirige la voz procesada a CABLE Input. Cualquier aplicación que escuche CABLE Output podrá recibirla. Pulsa Intro para terminar. Si se produce un error, la prueba termina sin enviar voz sin filtrar. El experimento requiere el dispositivo estándar o un alias reconocido, no se reconecta automáticamente y aún requiere validación en una RTX física.

### Preparación del micrófono en Windows 11 x64

El motor NVIDIA Audio Effects funciona por separado de la aplicación Broadcast. Para entregar su salida a otras aplicaciones estamos evaluando **VB-CABLE estándar**, de [VB-Audio](https://www.vb-cable.com/). VB-CABLE es donationware. Se agradecen todas las contribuciones y se puede [donar o adquirir una licencia](https://vb-audio.com/Services/licensing.htm). La cámara no necesita este controlador de audio.

El [manual de VB-CABLE, página 6](https://vb-audio.com/Cable/VBCABLE_ReferenceManual.pdf) y el INF de Pack 46 describen tres dispositivos para un cable. El programa receptor debe elegir **CABLE Output** como micrófono. Pulse envía audio a **CABLE Input** y no utiliza **CABLE In 16 Ch**. VB-CABLE es compartido. Otra aplicación también podría enviar sonido al cable. No ofrece una entrada exclusiva. El nombre de Windows se puede personalizar desde las opciones avanzadas. Windows puede elegir el cable como predeterminado al instalarlo. El fabricante requiere reiniciar después de instalar o desinstalar.

El comando de solo lectura `--audio-plan` consulta las instancias de audio, incluso las desconectadas o deshabilitadas, y los dispositivos de audio activos. Solo muestra estados y cantidades del cable estándar. No guarda identificadores ni abre el micrófono.

| Estado | Decisión |
| --- | --- |
| ABSENT | No se detecta el adaptador. Comprobar Audio Effects antes de ofrecer la instalación opcional. |
| READY | Un cable y sus dos extremos activos. Reutilizar antes de considerar otra instalación. |
| REVIEW | Hay una instalación incompleta, duplicada o con nombres cambiados. No reinstalar ni enviar audio. |
| DEFAULT | El cable está predeterminado para algún uso de Windows. Revisar las rutas antes de transmitir. |
| UNKNOWN | La consulta falló. No inferir ausencia. |

El flujo de [verificación en Windows](.github/workflows/driver.yml) descarga el [paquete original](https://vb-audio.com/Cable/), valida su SHA-256, las firmas de los ejecutables y el catálogo de Microsoft. Comprueba el SYS y el INF contra el catálogo con la política de controladores de Windows. No instala, no eleva permisos y no publica el paquete. La autorización de distribución silenciosa de VB-Audio exige conservar el paquete completo, la atribución y la opción de contribuir. En entornos profesionales aplican condiciones de licencia adicionales. No incluye Voicemeeter ni los cables A+B o C+D.

En Windows 11 se pueden personalizar las etiquetas sin editar el controlador. Cuando la ruta está lista, `--cable-settings mic` abre las propiedades de **CABLE Output** para llamarlo **Pulse**. Con `--cable-settings send` se puede llamar **Pulse Link** a **CABLE Input**. Hay que mantener esos dos extremos disponibles. La opción `--cable-settings extra` abre **CABLE In 16 Ch**. Si ninguna otra aplicación lo usa, se puede desactivar en Windows y volver a habilitarlo desde `--cable-settings list`. El programa solo abre la página de ajustes y no hace cambios de sistema. Algunas aplicaciones pueden añadir el nombre del fabricante a la etiqueta. Si los datos del adaptador son ambiguos, se bloquea el envío de audio.

**Aviso sobre RTX 40.** La [revisión de paquetes para Windows](setup/README.md) identifica un problema de confianza del instalador de vídeo 0.7.6 para Ada. No lo instales para esta prueba. No hace falta instalar Broadcast.
