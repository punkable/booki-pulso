<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/firma-oscuro.svg"/>
    <img src="assets/brand/firma.svg" width="340" alt="Pulso · Vídeo por Booki"/>
  </picture>
</h1>

**Pulso** graba desde el dock de [Booki 3](https://github.com/punkable/booki). **Estudio** combina vídeo, fotos y sonido en una línea de tiempo por capas. Puedes activar cada complemento por separado.

**Alfa 0.1.2 · Windows x64 y ARM64 · Interfaz en español**

[Descargas públicas](https://github.com/punkable/booki-pulso/releases) · [Guía de uso](docs/edicion.md) · [Cambios](docs/0.1.2.md) · [Privacidad](docs/privacidad.md)

## Empezar desde tu Booki

1. Actualiza tu instalación desde **Ajustes → Actualizar Booki**. Si aún no tienes Booki, [descarga el instalador oficial](https://github.com/punkable/booki/releases).
2. En **Ajustes → Complementos** activa Pulso, Estudio o ambos. En la pestaña de cada uno pulsa **Instalar**. Booki descarga el ejecutable correspondiente y verifica el manifiesto firmado. Puedes hacerlo sin iniciar sesión en GitHub.
3. Instala FFmpeg desde el catálogo cuando se solicite. Desde Booki 3.0.2, la actualización del dock también busca versiones de los complementos activos que ya instalaste. Puedes usar **Actualizar** en cada pestaña en cualquier momento.
4. Para probar sin capturar datos reales, usa **Ensayar con Pulso**. Abre **Estudio → Abrir editor → Tomas** y elige una grabación de ensayo. **F11** ocupa el monitor y **Espacio** reproduce o pausa.

## Del dock al montaje

Fija el widget **Pulso** al dock. Desde Booki 3.0.1, pulsa el círculo rojo y elige **Grabar pantalla completa (principal)** o **Elegir ventana o juego**. El menú indica qué audio se incluirá. La selección de pantalla inicia la grabación directamente. En Booki 3.0.0 el círculo abre Ajustes. Pausa y reanuda dentro del mismo vídeo, corta para preparar otra toma o vuelve al dock con la cuadrícula. En un escritorio extendido puedes pasar los mandos al segundo monitor.

![Reproducción en la ventana de Estudio](docs/screenshots/qhd-play.png)

Arrastra vídeos, fotos y audio desde el Explorador a Estudio. Mueve una capa por su cabecera o recorta por los bordes. **Ctrl+B** divide, **Ctrl+D** separa el sonido y las flechas recorren fotogramas. En **Clips**, añade un fondo con **Color** y selecciona el primer plano para aplicar **Croma**.

| Foto original | Croma al 20 % y fondo azul |
| --- | --- |
| ![Foto con pantalla verde](docs/screenshots/green.png) | ![La misma foto con una capa de color](docs/screenshots/keyed.png) |

Pulsa **A** para mezclar pistas, escuchar una sola, crear fundidos o dibujar cambios de volumen. En **Proxies** puedes preparar copias ligeras para el visor. **Guardar como** conserva las decisiones de edición y las referencias a los medios. **Exportar MP4** crea un vídeo nuevo a partir de los originales.

![Mezclador con automatización y medidor estéreo](docs/screenshots/mixer.png)

Las capturas proceden de la ventana de Estudio en Windows con material sintético. La prueba automatiza los controles y lee la superficie de Direct2D. La fluidez depende del equipo y del montaje.

## Antes de compartir

Los complementos usan tu perfil de Booki. Conserva copias de los originales y de tus proyectos. Una captura puede incluir otras aplicaciones, avisos y conversaciones. Revisa los medios antes de compartirlos. Para comunicar un fallo, [abre una incidencia](https://github.com/punkable/booki-pulso/issues) con pasos reproducibles, versión de Windows, GPU y escala de pantalla. Usa medios de ensayo y omite datos privados.

[Compilación y protocolo](docs/desarrollo.md) · [Arquitectura propuesta](docs/arquitectura.md) · [Identidad visual](assets/brand/Identidad.md) · [Fuentes OFL](ui/fonts/OFL.txt)
