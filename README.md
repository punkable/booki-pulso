<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/firma-oscuro.svg"/>
    <img src="assets/brand/firma.svg" width="340" alt="Pulso · Vídeo por Booki"/>
  </picture>
</h1>

**Pulso** graba desde el dock de [Booki 3](https://github.com/punkable/booki/tree/feature/3.0). **Estudio** combina vídeo, fotos y sonido en una línea de tiempo por capas. Puedes activar cada complemento por separado.

**Alfa 0.1.0 · Windows x64 · Interfaz en español**

[Descargar desde GitHub Actions](https://github.com/punkable/booki/actions/workflows/media-preview.yml?query=branch%3Afeature%2F3.0) · [Guía de uso](docs/edicion.md) · [Cambios](docs/0.1.0.md) · [Privacidad](docs/privacidad.md)

## Empezar

1. Inicia sesión en GitHub. Abre la última ejecución correcta de la rama **feature/3.0** y descarga **Booki-3-media-test-x64** en **Artifacts**. La descarga es temporal. Consulta la fecha de caducidad en GitHub.
2. Cierra Booki desde la bandeja. Extrae el ZIP completo en una carpeta nueva y conserva la carpeta **media** junto a **booki-dock.exe**. Revisa **LEEME.txt** y **SHA256SUMS.txt** antes de abrir el dock. Esta alfa todavía no tiene firma de producción.
3. En **Ajustes → Complementos**, activa Pulso, Estudio o ambos. Acepta la instalación de FFmpeg desde el catálogo si se solicita. Los dos complementos ya vienen en el ZIP.
4. Para probar sin capturar datos reales, usa **Ensayar con Pulso**. Abre **Estudio → Abrir editor → Tomas** y elige una grabación de ensayo. **F11** ocupa el monitor y **Espacio** reproduce o pausa.

## Del dock al montaje

Fija el widget **Pulso** al dock. El círculo rojo prepara una grabación de pantalla o ventana. Comprueba las fuentes de audio antes de confirmar. Pausa y reanuda dentro del mismo vídeo, corta para preparar otra toma o vuelve al dock con la cuadrícula. En un escritorio extendido puedes pasar los mandos al segundo monitor.

![Reproducción en la ventana de Estudio](docs/screenshots/qhd-play.png)

Arrastra vídeos, fotos y audio desde el Explorador a Estudio. Mueve una capa por su cabecera o recorta por los bordes. **Ctrl+B** divide, **Ctrl+D** separa el sonido y las flechas recorren fotogramas. En **Clips**, añade un fondo con **Color** y selecciona el primer plano para aplicar **Croma**.

| Foto original | Croma al 20 % y fondo azul |
| --- | --- |
| ![Foto con pantalla verde](docs/screenshots/green.png) | ![La misma foto con una capa de color](docs/screenshots/keyed.png) |

Pulsa **A** para mezclar pistas, escuchar una sola, crear fundidos o dibujar cambios de volumen. En **Proxies** puedes preparar copias ligeras para el visor. **Guardar como** conserva las decisiones de edición y las referencias a los medios. **Exportar MP4** crea un vídeo nuevo a partir de los originales.

![Mezclador con automatización y medidor estéreo](docs/screenshots/mixer.png)

Las capturas proceden de la ventana de Estudio en Windows con material sintético. La prueba automatiza los controles y lee la superficie de Direct2D. La fluidez depende del equipo y del montaje.

## Antes de compartir

La alfa usa un perfil **Booki Alpha**. Conserva copias de los originales y de tus proyectos. Una captura puede incluir otras aplicaciones, avisos y conversaciones. Revisa los medios antes de compartirlos. Para comunicar un fallo, [abre una incidencia](https://github.com/punkable/booki-pulso/issues) con pasos reproducibles, versión de Windows, GPU y escala de pantalla. Usa medios de ensayo y omite datos privados.

[Compilación y protocolo](docs/desarrollo.md) · [Arquitectura propuesta](docs/arquitectura.md) · [Identidad visual](assets/brand/Identidad.md) · [Fuentes OFL](ui/fonts/OFL.txt)
