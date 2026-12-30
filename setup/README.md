# Dependencias de Pulse para Windows 11 y RTX 40

El archivo [rtx40.json](rtx40.json) es una lista de candidatos para pruebas de procedencia. **No autoriza descargas en el cliente ni la ejecución de instaladores.** Una coincidencia de SHA-256 solo permite saber que se recibió el mismo archivo.

## Audio

- El [paquete de Audio Effects para Ada](https://www.nvidia.com/en-us/geforce/broadcasting/broadcast-sdk/resources/) superó la verificación de Windows con NVIDIA Corporation como editor. La prueba no valida la calidad del efecto ni su rendimiento en una GPU.
- El [controlador de VB-Audio](https://www.vb-cable.com/) superó la [prueba de catálogo, SYS e INF](https://github.com/punkable/booki-pulso/actions/runs/52754079749). Es opcional y compartido. Para usarlo hay que conservar el paquete original, su identificación como donationware y la posibilidad de contribuir. En entornos profesionales deben revisarse las [condiciones de licencia](https://vb-audio.com/Services/licensing.htm).
- En Booki se comprueba primero el estado del cable. Preparar solo está disponible tras una prueba satisfactoria del motor y sin un cable detectado. Se repite la detección antes de descargar. La vista previa guarda el ZIP verificado sin extraer, ejecutar, elevar ni instalar nada.
- La [documentación del fabricante](https://vb-audio.com/Cable/VBCABLE_ReferenceManual.pdf) pide reiniciar y advierte que Windows puede cambiar los dispositivos predeterminados. No hay que ejecutar el instalador a ciegas al actualizar el complemento. Una instalación existente puede hacer que el instalador ofrezca desinstalar.
- Si se usa la salida adicional de 16 canales en otras aplicaciones hay que dejarla habilitada. Se puede prescindir de ella para Pulse. Renombrar las etiquetas de los extremos en Windows no modifica el controlador ni garantiza que todas las aplicaciones oculten el nombre de VB-Audio.

Una alternativa comercial, [Thin Audio Gateway](https://software.muzychenko.net/en/thin-audio-gateway/), admite nombres personalizados y comunicación por memoria compartida. Su documentación describe dos extremos. Antes de adoptarla habría que confirmar por escrito el soporte de una variante con solo captura, su firma, la distribución y el precio. No es una dependencia de esta rama.

## Vídeo bloqueado para distribución

El [control de firmas](https://github.com/punkable/booki-pulso/actions/runs/52755881836) rechazó el candidato VFX 0.7.6 para Ada. Windows devolvió 0x800B010A al verificar la cadena de NVIDIA DVS Dev Signing. No se incluye el instalador ni se cambia la confianza de Windows. No se debe promocionar ese candidato a instalación automática. El resultado es independiente del de Audio Effects.

La [guía oficial de VFX 1.0 para Windows](https://docs.nvidia.com/maxine/vfx/1.0.0/WindowsVFXSDK/InstalltheVFXSDK.html) documenta módulos independientes. Para minimizar el tamaño interesa probar primero la segmentación de personas y reutilizar la máscara para verde y desenfoque. Hace falta validar la API, los términos de redistribución y la procedencia de esos módulos antes de sustituir el motor actual. Las credenciales de NGC corresponden al entorno privado del desarrollador. Nunca deben aparecer en un complemento, una compilación descargable o un diagnóstico.
