# Cámara virtual Pulse

Componente COM x64 que Windows 11 carga con [Media Foundation](https://learn.microsoft.com/windows/win32/api/mfvirtualcamera/nf-mfvirtualcamera-mfcreatevirtualcamera). El adaptador COM de Rust se basa en [Patina, revisión 87d245e](https://github.com/FedericoPicado/Patina/tree/87d245e2ef25194b13228600311ce3dbc2c9db40/crates/patina-source) de Federico Picado Naranjo, con [licencia MIT](LICENSE-MIT). Se adaptaron la fábrica de clases, el activador, los atributos, la fuente y el flujo. La identificación, el registro, el transporte y la conversión del vídeo corresponden a Pulse. El paquete debe conservar el aviso MIT.

## Ciclo de vida

- La compilación completa incorpora la DLL. Al confirmar la activación, el ejecutable elevado comprueba la cuenta y escribe la imagen en una carpeta propia de Archivos de programa. Usa su SHA-256 para identificarla. Registra un CLSID propio en la vista de 64 bits de HKLM. La prueba admite una cuenta administradora por equipo, con elevación de esa misma cuenta.
- El registro persiste. Pulse reconoce también la DLL de la primera prueba x64 de esta cámara si coinciden el SHA-256 autorizado, el tamaño, la ubicación y la cuenta. La cámara se crea con acceso para el usuario actual y duración de sesión solo al compartir. Deja de compartir antes de cerrar una llamada. Para retirar el registro elige **Dispositivos → Quitar cámara virtual Pulse**. Si Windows sigue usando el archivo puede ser necesario reiniciar.
- El servicio de cámara crea el canal de memoria con permisos para el sistema, el servicio local y la cuenta que activó Pulse. El registro de la cuenta es local. El panel verifica el propietario del canal. Los procesos que se ejecuten con la misma cuenta pueden acceder al canal, por lo que compartir presupone confianza en esos procesos.
- Se usa NV12 progresivo a 1280 × 720 y 30 fps. Si el panel entrega menos fotogramas se reutiliza el último resultado durante menos de 500 ms. La fuente devuelve negro si se agota el plazo o no hay un resultado disponible. La fuente carece de acceso directo a los sensores por diseño. La aplicación de destino podría congelar su propia última imagen al cerrar la sesión.

## Validación pendiente en Windows 11 x64

1. Iniciar con los dispositivos apagados. Cancelar el permiso de activación y comprobar que sigue funcionando la vista privada. Repetir y aceptar con la misma cuenta.
2. Compartir una escena de prueba sin datos privados. Seleccionar Pulse en la aplicación de destino y comprobar movimiento, colores, relación de aspecto y los tres efectos. Repetir con dos consumidores.
3. Desconectar la webcam. Verificar que la salida se oscurece o termina y que la aplicación receptora no eligió otra cámara. Repetir cerrando Pulse.
4. Cerrar las aplicaciones de prueba y retirar el registro con Pulse. Verificar que la vista privada funciona sin registro. Comprobar que el audio físico y los dispositivos predeterminados no han cambiado.
