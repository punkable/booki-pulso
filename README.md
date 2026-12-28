# Booki Pulso y Estudio

Complementos opcionales para [Booki](https://github.com/punkable/booki) en Windows. Proyecto en desarrollo. Todavía no hay aplicaciones instalables.

| Biblioteca Rust | Alcance actual |
| --- | --- |
| pulso | Política de reducción de carga para el perfil de grabación |
| estudio | Encuadre vertical y cálculo de tasa de vídeo para un tamaño objetivo |
| media | Dimensiones de salida horizontales y verticales |

La captura, reproducción, interfaz y codificación aún están en diseño. Consulta la [arquitectura propuesta](docs/arquitectura.md).

## Verificación local

Con Rust estable y Cargo, desde la raíz del repositorio

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```
