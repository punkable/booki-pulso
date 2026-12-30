# Audio virtual y motores opcionales de Pulse para Windows 11

El archivo [rtx40.json](rtx40.json) es una lista de candidatos para pruebas de procedencia. **No autoriza descargas en el cliente ni la ejecución de instaladores.** Una coincidencia de SHA-256 solo permite saber que se recibió el mismo archivo.

## Audio

- El [paquete de Audio Effects para Ada](https://www.nvidia.com/en-us/geforce/broadcasting/broadcast-sdk/resources/) superó la verificación de Windows con NVIDIA Corporation como editor. La prueba no valida la calidad del efecto ni su rendimiento en una GPU.
- El [controlador de VB-Audio](https://www.vb-cable.com/) superó la [prueba de catálogo, SYS e INF](https://github.com/punkable/booki-pulso/actions/runs/52754079749). Es opcional y compartido. Para usarlo hay que conservar el paquete original, su identificación como donationware y la posibilidad de contribuir. En entornos profesionales deben revisarse las [condiciones de licencia](https://vb-audio.com/Services/licensing.htm).
- En Booki se comprueba primero el estado del cable. Si no hay cable, se ofrece instalarlo. Tras confirmar, Booki valida automáticamente el filtro de voz local, sin abrir el micrófono. No requiere NVIDIA. Se repite la detección antes de descargar. En la rama de integración de Booki, Instalar requiere una segunda confirmación. Booki descarga el paquete desde el fabricante, comprueba tamaño, SHA-256 y firmas con Windows, y solicita elevación solo para el instalador. NVIDIA puede mostrar su propio asistente. Para VB-CABLE se solicita la instalación del paquete estándar con `-i -h`. Este modo requiere validación en hardware. La [prueba de los paquetes](https://github.com/punkable/booki/actions/runs/52758633806) no ejecuta ninguno de los dos.
- La [documentación del fabricante](https://vb-audio.com/Cable/VBCABLE_ReferenceManual.pdf) pide reiniciar y advierte que Windows puede cambiar los dispositivos predeterminados. No hay que ejecutar el instalador a ciegas al actualizar el complemento. Una instalación existente puede hacer que el instalador ofrezca desinstalar.
- Si se usa la salida adicional de 16 canales en otras aplicaciones hay que dejarla habilitada. Se puede prescindir de ella para Pulse. Renombrar las etiquetas de los extremos en Windows no modifica el controlador ni garantiza que todas las aplicaciones oculten el nombre de VB-Audio.

Una alternativa comercial, [Thin Audio Gateway](https://software.muzychenko.net/en/thin-audio-gateway/), admite nombres personalizados y comunicación por memoria compartida. Su documentación describe dos extremos. Antes de adoptarla habría que confirmar por escrito el soporte de una variante con solo captura, su firma, la distribución y el precio. No es una dependencia de esta rama.

## Instalador opcional de NVIDIA VFX bloqueado para distribución

Los dos modelos locales de cámara usan Windows ML y funcionan independientemente de este instalador.

El [control de firmas](https://github.com/punkable/booki-pulso/actions/runs/52756896436) rechazó el candidato VFX 0.7.6 para Ada. Windows devolvió 0x800B010A al verificar la cadena de NVIDIA DVS Dev Signing. No se incluye el instalador ni se cambia la confianza de Windows. No se debe promocionar ese candidato a instalación automática. El resultado es independiente del de Audio Effects.

La [guía oficial de VFX 1.0 para Windows](https://docs.nvidia.com/maxine/vfx/1.0.0/WindowsVFXSDK/InstalltheVFXSDK.html) documenta módulos independientes. Para minimizar el tamaño interesa probar primero la segmentación de personas y reutilizar la máscara para verde y desenfoque. Hace falta validar la API, los términos de redistribución y la procedencia de esos módulos antes de sustituir el motor actual. Las credenciales de NGC corresponden al entorno privado del desarrollador. Nunca deben aparecer en un complemento, una compilación descargable o un diagnóstico.

La [ficha del núcleo de Maxine en NGC](https://api.ngc.nvidia.com/v2/resources/nvidia/maxine/vfx_sdk_core) anuncia versiones firmadas y restringe la descarga anónima. Esto no certifica un paquete concreto de Windows ni autoriza a redistribuir sus modelos. No se añade una autoridad de certificación al equipo ni se extraen componentes de Broadcast.

## Nombres y salida adicional

La vista previa reconoce Pulse y Pulse Link como alias del cable estándar. Abre las [propiedades de Windows](https://learn.microsoft.com/windows/win32/coreaudio/device-state-xxx-constants) del extremo elegido. No modifica los nombres del sistema ni deshabilita dispositivos por su cuenta. El [almacén de propiedades](https://learn.microsoft.com/windows/win32/api/mmdeviceapi/nf-mmdeviceapi-immdevice-openpropertystore) exige privilegios de administrador para escritura y no documenta que el cambio de etiqueta sea persistente.

[Getsu](https://github.com/skttr87/getsu/blob/main/src/cable_visibility.py) ofrece una referencia para ocultar la salida de 16 canales. Usa interfaces de política de audio sin contrato público estable. Para automatizarlo de manera reversible habría que distinguir un cable recién instalado por Booki de uno existente, comprobar que el extremo extra no esté en uso ni sea el predeterminado, identificarlo sin ambigüedad y restaurar el estado anterior. Nunca se debe deshabilitar el adaptador completo.

## Por qué se conserva el cable estándar

**Organizar VB-CABLE** abre las propiedades de cada extremo que Pulse puede identificar. Las entradas de envío y recepción deben permanecer activas. Solo se ofrece la opción de abrir la salida de 16 canales si se ha identificado de forma inequívoca. En sus propiedades, el usuario puede elegir **No permitir** y revertir la decisión desde la lista de dispositivos de sonido. La aplicación no invoca interfaces privadas de Windows ni modifica el registro.

Se revisaron [Pattie](https://github.com/RankJay/pattie), [hostmic](https://github.com/Nopitch/hostmic) y [acxmic](https://github.com/nezucloud/acxmic). Sus rutas de desarrollo documentan firmas de prueba. El catálogo de [DeckX v1.0.17](https://github.com/DeckX-Development/DeckX-Virtual-Audio-Driver/releases/tag/v1.0.17) contiene una firma de SignPath Foundation. No se confirmó la [firma de Microsoft requerida para un controlador nuevo](https://learn.microsoft.com/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-). No se instala ningún certificado raíz ni se cambia la política de arranque de Windows.
