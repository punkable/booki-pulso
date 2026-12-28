# Distribución y experiencia propuestas

## Instalación

Booki conserva las fichas de sus complementos, los mandos nativos y el protocolo de comunicación. Las pestañas Pulso y Estudio aparecen de manera independiente al activar cada complemento. Biblioteca forma parte de Pulso y permite reproducir y organizar grabaciones sin instalar Estudio. Estudio también podrá abrir archivos locales sin Pulso.

Al instalar Pulso mostrar «Incluir Estudio» sin marcar. Indicar descarga e instalación por componente y total a partir de paquetes reales de la arquitectura elegida. Sin descargas implícitas. Desactivar oculta su pestaña y sus atajos. Desinstalar elimina los binarios y respeta los proyectos y los medios.

Construir dos paquetes independientes para x64 y ARM64. La biblioteca media comparte código en compilación. Medir el coste de duplicar código antes de introducir dependencias binarias compartidas. Comparar instalador, tiempo de arranque, CPU y memoria del dock base, con complementos inactivos y durante el uso. Cerrar ventanas sin trabajos pendientes libera el proceso correspondiente.

Inicialmente publicar paquetes versionados con URL y SHA-256 fijados en el catálogo del dock. El catálogo actual requiere actualizar Booki para cambiar una versión fijada. Para actualizaciones independientes se necesita un manifiesto firmado que declare versión, arquitectura, tamaño, hash y compatibilidad del protocolo. Verificar antes de extraer, instalar en una carpeta nueva, validar arranque y conservar la última versión válida. Diferir cambios mientras haya capturas o exportaciones. No distribuir claves privadas ni aceptar paquetes arbitrarios indicados por un proyecto.

## Biblioteca y edición

- Últimas sesiones en el dock. Cargar únicamente las miniaturas visibles desde la caché de Windows. No explorar el equipo ni reproducir automáticamente vídeos en segundo plano.
- Editar abre Estudio con una línea de tiempo de vídeo y audio. Superponer vídeo, imagen, cámara o texto. Ordenar capas, ocultar, bloquear y ajustar posición, escala, opacidad, recorte y tiempo. Añadir fotogramas clave para cambiar estas propiedades durante el clip. Los subtítulos, máscaras y anotaciones son editables. Quedan fuera el modo tutorial y los destacados automáticos.
- Guardar versiones como listas de operaciones y referencias a originales. Cada exportación conserva una instantánea del proyecto. Restaurar una versión crea otra y mantiene las posteriores. Permitir volver a vincular un archivo movido.
- Ofrecer copias de baja resolución solo cuando la reproducción lo necesite. Usar los originales al exportar y advertir si faltan. Mostrar espacio recuperable por cachés, temporales y copias de baja resolución. Proteger originales, trabajos activos y referencias de cualquier versión. Mostrar selección y tamaño antes de limpiar.
- Portapapeles por acción explícita para copiar archivo, ruta, fotograma o fragmento renderizado. Avisar si el historial del sistema puede conservarlo. No publicar rutas ni títulos en registros.
- Cola persistente con un trabajo activo por defecto. Pausar el despacho al jugar o grabar. Suspender trabajos activos solo cuando el motor permita reanudar sin perder datos. Verificar destino, espacio y codificador. Escribir un temporal, validar el resultado y evitar sobrescrituras.

## Exportación inteligente

| Formato | 1080p | QHD |
| --- | --- | --- |
| Horizontal 16:9 | 1920 × 1080 | 2560 × 1440 |
| Vertical 9:16 | 1080 × 1920 | 1440 × 2560 |

Usar QHD para la opción comercial «2K» y mostrar siempre los píxeles exactos. Ofrecer YouTube, vídeo vertical para Shorts, Reels o TikTok, archivo local y límite de MB. No subir automáticamente. Por defecto encajar todo el original horizontal sobre un fondo desenfocado para vertical. Ofrecer color plano y recorte reposicionable. Aplicar las máscaras de privacidad también al fondo.

Recordar el último ajuste exitoso por proyecto para exportar de nuevo en un clic. Validar el hardware y avisar de ampliaciones de resolución. Para un límite de tamaño, restar el audio y reservar margen. Comprobar el archivo final y proponer reducir resolución o tasa si no cumple.

## Referencias funcionales

- [OpenCut](https://github.com/OpenCut-app/OpenCut) está en reescritura. Inspira la separación de paneles y núcleo Rust.
- [Kdenlive](https://github.com/KDE/kdenlive/blob/master/src/assets/keyframes/model/keyframemodel.cpp) integra fotogramas clave con deshacer y rehacer.
- [Shotcut](https://github.com/mltframework/shotcut/blob/master/src/proxymanager.cpp) gestiona copias ligeras para edición.
- [OpenShot](https://github.com/OpenShot/openshot-qt/blob/develop/src/classes/export_validation.py) valida las opciones de exportación según capacidades.

Desarrollar el código de forma independiente y revisar licencias de dependencias antes de distribuir.
