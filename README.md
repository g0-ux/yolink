# puente

Usar el mouse y el teclado de dos compus como si fueran una sola, por la red local. Sin compartir pantalla, sin cuentas y sin instalar nada mas.

Hecho en Rust para Windows 10 y Windows 11.

## Que hace

- El puntero sale por el borde que elijas y aparece en la otra compu. El teclado, los clics y la rueda siguen al puntero.
- `Ctrl+Alt+P` suelta el puntero y lo trae de vuelta al anfitrion (sirve desde las dos compus).
- Las teclas multimedia que mandan las combinaciones con Fn (volumen, silencio, play/pausa, siguiente, anterior, etc.) tambien pasan de una compu a la otra.
- Portapapeles compartido: copias texto, imagenes, archivos o carpetas y aparece en la otra compu. Las imagenes se pegan con `Ctrl+V`; los archivos y carpetas se guardan en `Descargas\Puente` y quedan listos para pegar.
- Si lo que copias pesa 500 MB o mas, pregunta antes de mandarlo.
- Se encuentran solas en la red local (UDP), sin configurar IPs. Tambien podes poner la IP del anfitrion a mano.
- Ventana oscura con el estado, el ping y todos los ajustes, desde el icono de la bandeja.
- Actualizacion automatica desde este repositorio: al arrancar busca una version nueva, la baja, la verifica con sha256 y se reinicia sola. En el cambio se borra el exe viejo y `puente.log`; `puente.txt` no se toca.

## Como se usa

1. Las dos compus en la misma red (mismo wifi o router).
2. En la compu con el teclado y el mouse (anfitrion), deja `modo = anfitrion` en `puente.txt`.
3. En la otra compu (cliente), pon `modo = cliente` en su `puente.txt`.
4. Doble clic en `puente.exe` en las dos. No aparece ventana negra: queda en segundo plano con un icono en la bandeja, al lado del reloj.
5. La primera vez Windows pregunta por el firewall: permitir en redes privadas.

Para cerrarlo: clic derecho en el icono de la bandeja > Salir.

Las dos compus muestran su IP local solas, en la bandeja y con clic derecho > Copiar IP.

Tambien corre desde cmd:

```
puente.exe anfitrion
puente.exe cliente
puente.exe diagnostico
```

Si la compu que tiene el teclado esta a la izquierda de la otra, cambia `borde = derecha` por `borde = izquierda` en `puente.txt` en las dos.

## Ajustes (`puente.txt`)

Se crea solo al abrir por primera vez, junto al `.exe`. Los valores invalidos se ignoran y queda el de la tabla.

| Ajuste | Por defecto | Que hace |
| --- | --- | --- |
| `modo` | `anfitrion` | `anfitrion` o `cliente`, para abrir el `.exe` sin argumentos |
| `segundo_plano` | `si` | `si`: sin ventana y con icono en la bandeja. `no`: ventana normal |
| `logs` | `no` | `si`: guarda los mensajes en `puente.log` |
| `portapapeles` | `si` | `si`: pasan texto, imagenes, archivos y carpetas |
| `actualizar` | `si` | `si`: al arrancar busca e instala la version nueva sola |
| `puerto` | `47800` | puerto TCP por donde viaja el mouse y el teclado |
| `puerto_descubrimiento` | `47801` | puerto UDP para que se encuentren solas |
| `borde` | `derecha` | por donde sale el puntero: `izquierda`, `derecha`, `arriba` o `abajo` |
| `ip` | vacio | IP del anfitrion. Vacio o `auto` = la busca sola |
| `ping_por_segundo` | `500` | cuantas veces por segundo se manda el movimiento (1 a 1000) |
| `actualizar_url` | version.txt del repo | direccion del `version.txt` (normalmente no se toca) |

Ejemplo completo en [`puente.txt.ejemplo`](puente.txt.ejemplo).

## Ventana

- Clic izquierdo en el icono de la bandeja (o clic derecho > Abrir) abre la ventana.
- Muestra el estado: "Conectado con <IP>" en verde con el ping, o "Buscando otra computadora..." en amarillo si todavia no hay conexion.
- Interruptores: Portapapeles, Segundo plano, Actualizacion automatica y Logs.
- "Guardar y reiniciar" aparece cuando cambias algo que necesita reiniciar (modo, segundo plano, actualizar, borde, puertos, IP o ping). El resto se guarda con "Guardar cambios".
- Cerrar la ventana la esconde: puente sigue en la bandeja.

## Si algo no anda

- Corre `puente.exe diagnostico` en cada compu: prueba si puede mover el cursor y si puede escuchar el mouse. Tarda 6 segundos.
- "no encontre al anfitrion": revisa que el anfitrion este abierto y que Windows no haya bloqueado el firewall. Si sigue, pone la IP del anfitrion en `ip =`.
- El puntero no se mueve en la otra compu: proba correr el cliente como administrador.
- Para activar el log y ver que paso: `logs = si` en `puente.txt` o el interruptor Logs en la ventana. El log queda en `puente.log`, junto al `.exe`.

## Aviso de Windows (SmartScreen)

Windows puede mostrar "Windows protegio tu PC" porque `puente.exe` no esta firmado con un certificado de pago. No es un virus. Para abrirlo: Mas informacion > Ejecutar de todas formas. Para que no vuelva a preguntar en esa compu: clic derecho en el `.zip` antes de descomprimirlo > Propiedades > tildar "Desbloquear" > Aceptar.

## Como compilar

Instala [Rust](https://rustup.rs/) y en la carpeta del proyecto:

```
cargo build --release
```

El `.exe` queda en `target\release\puente.exe`.

Pruebas:

```
rustc --edition 2021 --test pruebas/nativo.rs -o pruebas.exe
pruebas.exe
```

o en Linux/macOS:

```
rustc --edition 2021 --test pruebas/nativo.rs -o /tmp/pruebas && /tmp/pruebas
```

## Estructura

- `src/main.rs`: arranque, argumentos y modo diagnostico.
- `src/host.rs`: anfitrion (captura mouse y teclado, cursor virtual, portapapeles).
- `src/cliente.rs`: cliente (mueve su cursor, manda su teclado, portapapeles).
- `src/red.rs`: descubrimiento UDP y conexion TCP.
- `src/protocolo.rs`: mensajes binarios entre las dos compus.
- `src/portapapeles.rs`: texto, imagenes, archivos y carpetas.
- `src/interfaz.rs`: ventana oscura con egui.
- `src/bandeja.rs`: icono y menu de la bandeja de Windows.
- `src/config.rs`: lectura y guardado de `puente.txt`.
- `src/actualizar.rs`: actualizacion automatica y reinicio.
- `src/keys.rs`: traduccion de teclas entre rdev y enigo.
- `src/logica.rs`: matematica del cursor virtual (se prueba sin mouse ni red).
- `src/estado.rs`, `src/registro.rs`, `src/diagnostico.rs`, `src/sha256.rs`: estado compartido, log, diagnostico y verificacion de descargas.
- `pruebas/nativo.rs`: pruebas sin dependencias externas.

## Licencia

Uso libre y gratuito. Si lo compartis, menciona el repo.
