# Efectos sobre la cámara física en Windows 11

## Qué recibe una videollamada

Pulse 1.0 procesa una copia del vídeo y entrega el resultado en su propia cámara virtual. Si WhatsApp selecciona la webcam USB directamente, recibe el flujo que ofrece esa cámara. Cambiar la cámara predeterminada, asignar otro nombre a Pulse o aplicar [un efecto de MediaCapture](https://learn.microsoft.com/en-us/uwp/api/windows.media.capture.mediacapture.addvideoeffectasync) dentro del panel no sustituye la señal que abre otra aplicación.

Mantén el vídeo de la llamada apagado hasta comprobar el fondo en la aplicación receptora. La vista privada de Pulse solo acredita lo que procesa Pulse. El control para cortar la salida virtual tampoco puede detener una webcam que WhatsApp abre de forma independiente.

## Vía de integración sin Windows Studio Effects

Microsoft admite [Device MFT en cámaras UVC](https://learn.microsoft.com/en-us/windows-hardware/drivers/stream/uvc-camera-implementation-guide#device-mft-chaining). Una transformación de dispositivo participa en el procesamiento de la fuente física en Media Foundation. El receptor continúa seleccionando la cámara USB. La compatibilidad depende del controlador, los formatos y la ruta de captura del receptor. Hay que demostrarla con una llamada real, incluso si funciona en la aplicación Cámara.

1. Identificar fabricante y producto USB, controlador y formatos. Los códigos VID y PID sirven para una primera clasificación. Varias cámaras económicas pueden compartirlos. No se necesita el número de serie. Confirmar modelo e interfaz antes de definir qué dispositivos admite el paquete.
2. Revisar la cadena existente y el soporte del fabricante para una [extensión INF](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/using-an-extension-inf-file). Windows 11 desde 22H2 admite hasta cuatro DMFT. Conservar los componentes previos, los pines y los controles. Un error de inicialización puede inutilizar la cámara en todas las aplicaciones. Evitar una asociación genérica a todas las webcams USB.
3. Probar primero una DLL de paso en Rust que implemente [IMFDeviceTransform](https://learn.microsoft.com/en-us/windows/win32/api/mftransform/nn-mftransform-imfdevicetransform) y las interfaces de eventos, control y cierre del dispositivo. Usar como referencia la [muestra de Microsoft](https://github.com/microsoft/Windows-driver-samples/tree/main/avstream/sampledevicemft). La DLL de cámara virtual actual implementa una fuente diferente.
4. Separar la captura de la segmentación. Reutilizar el procesamiento de retrato de Pulse en un proceso local, sin volver a abrir la webcam desde el panel. El componente de cámara necesita límites de latencia, gestión de formatos, aislamiento por sesión y validación del canal de intercambio. No cargar modelos descargados por el usuario en el servicio de cámara.
5. Con el efecto activo y el motor ausente o caducado, enviar negro o interrumpir la salida. Comprobar que ningún primer fotograma ni cambio de formato expone la imagen original. La extensión no puede prometer protección si una aplicación obtiene el flujo por otra ruta.
6. Validar la [firma y distribución del paquete](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs), instalar solo con consentimiento y ofrecer restauración completa. Probar desconexión, reanudación, clientes simultáneos, retirada del paquete y recuperación de la cámara original. Medir latencia, uso de memoria y fotogramas entregados junto con una llamada a otro equipo.

La versión actual no instala esta extensión. Este documento describe su evaluación técnica. No modifica controladores ni presupone que WhatsApp vaya a utilizar la ruta procesada.
