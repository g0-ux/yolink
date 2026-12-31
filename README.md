[Espanol](README.md) | [English](README.en.md)

# puente

Usar el mouse y el teclado de dos compus como si fueran una sola, por la red local. Sin compartir pantalla ni instalar nada mas. Hecho en Rust para Windows 10 y 11.

## Uso rapido

1. Las dos compus en la misma red.
2. En la compu con el teclado y el mouse (anfitrion), deja `modo = anfitrion` en `puente.txt`.
3. En la otra compu (cliente), pon `modo = cliente` en su `puente.txt`.
4. Doble clic en `puente.exe` en las dos. Queda en segundo plano con un icono al lado del reloj.
5. Si Windows pregunta por el firewall, permitir en redes privadas.

El puntero sale por el borde derecho y aparece en la otra compu. El teclado, los clics y la rueda siguen al puntero.

- `Ctrl+Alt+P`: trae el puntero de vuelta (sirve en las dos compus).
- Para cerrarlo: clic derecho en el icono de la bandeja > Salir.
- Clic izquierdo en el icono abre la ventana de ajustes y estado.

## Lo que hace

- Mouse y teclado entre las dos compus, sin compartir imagen.
- Portapapeles compartido: texto, imagenes, archivos y carpetas. Si pesa 500 MB o mas, pregunta antes. Los archivos se guardan en `Descargas\Puente`.
- Se encuentran solas en la red local. Tambien podes poner la IP del anfitrion a mano.
- Actualizacion automatica al arrancar desde este repo. Verifica la descarga y se reinicia sola. `puente.txt` no se toca.

## Si algo no anda

- Corre `puente.exe diagnostico` en cada compu: prueba mover el cursor y escuchar el mouse.
- "no encontre al anfitrion": revisa que el anfitrion este abierto y el firewall. Si sigue, pon la IP del anfitrion en `ip =`.
- El puntero no se mueve en la otra compu: proba correr el cliente como administrador.
- Para ver que paso, activa Logs en la ventana o pon `logs = si` en `puente.txt`. Queda en `puente.log`.
- Si Windows muestra "Windows protegio tu PC" (SmartScreen), es porque el exe no esta firmado: Mas informacion > Ejecutar de todas formas.

## Ajustes (`puente.txt`)

Se crea solo junto al `.exe`. Ejemplo completo en [`puente.txt.ejemplo`](puente.txt.ejemplo).

| Ajuste | Por defecto | Que hace |
| --- | --- | --- |
| `modo` | `anfitrion` | `anfitrion` o `cliente` |
| `segundo_plano` | `si` | `si`: solo bandeja. `no`: ventana normal |
| `logs` | `no` | `si`: guarda `puente.log` |
| `portapapeles` | `si` | `si`: comparte portapapeles |
| `actualizar` | `si` | `si`: busca version nueva al arrancar |
| `puerto` | `47800` | puerto TCP del mouse y el teclado |
| `puerto_descubrimiento` | `47801` | puerto UDP para encontrarse |
| `borde` | `derecha` | `izquierda`, `derecha`, `arriba` o `abajo` |
| `ip` | vacio | IP del anfitrion. Vacio o `auto` = la busca sola |
| `ping_por_segundo` | `500` | movimientos por segundo (1 a 1000) |
| `actualizar_url` | version.txt del repo | no hace falta tocarlo |

Si la compu con el teclado esta a la izquierda de la otra, pon `borde = izquierda` en las dos.

## Como compilar

Con [Rust](https://rustup.rs/) instalado:

```
cargo build --release
```

El `.exe` queda en `target\release\puente.exe`. Las pruebas estan en `pruebas/nativo.rs`; el codigo en `src/`.

## Licencia

Uso libre y gratuito. Si lo compartis, menciona el repo.
