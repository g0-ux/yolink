<p align="center"><img src="recursos/icono.png" width="112" alt="Yolink"></p>

<h1 align="center">Yolink</h1>

<p align="center">Tu mouse y tu teclado, en dos compus.<br>Por la red local, sin compartir pantalla y sin cuentas.</p>

<p align="center">Espanol | <a href="README.en.md">English</a></p>

Hecho en Rust para Windows 10 y 11.

## Uso rapido

1. Las dos compus en la misma red.
2. En la compu con el teclado y el mouse (anfitrion), deja `modo = anfitrion` en `yolink.txt`.
3. En la otra compu (cliente), pon `modo = cliente` en su `yolink.txt`.
4. Doble clic en `yolink.exe` en las dos. Queda en segundo plano con un icono al lado del reloj.
5. Si Windows pregunta por el firewall, permitir en redes privadas.

El puntero sale por el borde derecho y aparece en la otra compu. El teclado, los clics y la rueda siguen al puntero.

- `Ctrl+Alt+P`: trae el puntero de vuelta (sirve en las dos compus).
- Para cerrarlo: clic derecho en el icono de la bandeja > Salir.
- Clic izquierdo en el icono abre la ventana de ajustes y estado.

## Lo que hace

- Mouse y teclado entre las dos compus, sin compartir imagen.
- Portapapeles compartido: texto, imagenes, archivos y carpetas. Si pesa 500 MB o mas, pregunta antes. Los archivos se guardan en `Descargas\Yolink`.
- Se encuentran solas en la red local. Tambien podes poner la IP del anfitrion a mano.
- Actualizacion automatica al arrancar desde este repo. Verifica la descarga y se reinicia sola. `yolink.txt` no se toca.

## Si algo no anda

- Corre `yolink.exe diagnostico` en cada compu: prueba mover el cursor y escuchar el mouse.
- "no encontre al anfitrion": revisa que el anfitrion este abierto y el firewall. Si sigue, pon la IP del anfitrion en `ip =`.
- El puntero no se mueve en la otra compu: proba correr el cliente como administrador.
- Para ver que paso, activa Logs en la ventana o pon `logs = si` en `yolink.txt`. Queda en `yolink.log`.
- Si Windows muestra "Windows protegio tu PC" (SmartScreen), es porque el exe no esta firmado: Mas informacion > Ejecutar de todas formas.

## Ajustes (`yolink.txt`)

Se crea solo junto al `.exe`. Ejemplo completo en [`yolink.txt.ejemplo`](yolink.txt.ejemplo).

| Ajuste | Por defecto | Que hace |
| --- | --- | --- |
| `modo` | `anfitrion` | `anfitrion` o `cliente` |
| `segundo_plano` | `si` | `si`: solo bandeja. `no`: ventana normal |
| `logs` | `no` | `si`: guarda `yolink.log` |
| `portapapeles` | `si` | `si`: comparte portapapeles |
| `actualizar` | `si` | `si`: busca version nueva al arrancar |
| `puerto` | `47800` | puerto TCP del mouse y el teclado |
| `puerto_descubrimiento` | `47801` | puerto UDP para encontrarse |
| `borde` | `derecha` | `izquierda`, `derecha`, `arriba` o `abajo` |
| `ip` | vacio | IP del anfitrion. Vacio o `auto` = la busca sola |
| `ping_por_segundo` | `500` | movimientos por segundo (1 a 1000) |
| `actualizar_url` | version.txt del repo | no hace falta tocarlo |

Si la compu con el teclado esta a la izquierda de la otra, pon `borde = izquierda` en las dos.

Si venis de la version 0.5.0 (puente), al actualizar el exe se renombra solo a `yolink.exe` y los ajustes pasan de `puente.txt` a `yolink.txt` sin perder nada.

## Como compilar

Con [Rust](https://rustup.rs/) instalado:

```
cargo build --release
```

El `.exe` queda en `target\release\yolink.exe`. El icono y los datos de version se meten con `build.rs` (necesita `windres` o `rc.exe`). Las pruebas estan en `pruebas/nativo.rs`; el codigo en `src/`; el icono en `recursos/`.

## Licencia

Uso libre y gratuito. Si lo compartis, menciona el repo.
