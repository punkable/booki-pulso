# Pulso · Vídeo por Booki

El capibara de perfil lleva el símbolo de reproducción en la mejilla. La inclinación del nombre acompaña la dirección del vídeo. El ojo, el hocico y las dos orejas mantienen el parentesco con Booki.

## Uso

- En el dock, la bandeja y los accesos directos usa Pulso.ico. Incluye 16, 24, 32, 48, 64, 128 y 256 px. Para dibujarlo en la interfaz usa isotipo.svg.
- Para el encabezado de grabación usa logo.svg. Si el icono ya aparece al lado, usa solo pulso.svg.
- En la primera apertura, la ficha del complemento y el README usa firma.svg desde 280 px de ancho. La firma incorpora las letras originales de Booki.
- En superficies oscuras usa la variante con sufijo -oscuro. El isotipo conserva los mismos colores en ambos fondos.
- Deja libre alrededor del conjunto al menos el diámetro de una oreja. Conserva las proporciones y evita sombras o bordes añadidos.

## Color y movimiento

| Elemento | Color |
| --- | --- |
| Pelaje y punto de la i de Booki | #DFAA75 |
| Hocico | #B9875F |
| Tinta | #302F35 |
| Reproducción y texto sobre fondo oscuro | #FFFFFF |

Reserva el rojo para indicar una grabación activa. Muestra el estado junto al símbolo con texto o un contador. Mantén el capibara inmóvil durante la toma. Respeta la reducción de movimiento de Windows.

## Archivos

Los SVG tienen las letras convertidas en trazados. La muestra dock.png permite comparar tamaños. La firma usa el logotipo de texto de Booki de assets/brand/svg y su tipografía Booki Display. El capibara es una adaptación para Pulso.

Los ocho iconos de acción usan una cuadrícula de 24 px y heredan el color del texto con currentColor. El orden de acciones.png es grabar, pausa, reanudar, cortar, repetir, Estudio, audio y exportar.

Los widgets usan la silueta de Pulso sin placa incorporada. El dock calcula el fondo y las esquinas. Pulso cambia de reproducción a grabación o pausa. Estudio muestra una línea de tiempo y una flecha durante el procesamiento. Para regenerar los SVG ejecuta `node assets/dock.mjs`.
