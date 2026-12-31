<p align="center"><img src="recursos/icono.png" width="112" alt="Yolink"></p>

<h1 align="center">Yolink</h1>

<p align="center">Your mouse and keyboard, on two computers.<br>Over the local network, with no screen sharing and no accounts.</p>

<p align="center"><a href="README.md">Espanol</a> | English</p>

Made in Rust for Windows 10 and 11.

## Quick start

1. Both computers on the same network.
2. On the computer with the keyboard and mouse (host), keep `modo = anfitrion` in `yolink.txt`.
3. On the other computer (client), set `modo = cliente` in its `yolink.txt`.
4. Double-click `yolink.exe` on both. It runs in the background with an icon next to the clock.
5. If Windows asks about the firewall, allow it on private networks.

The pointer leaves through the right edge and appears on the other computer. The keyboard, clicks and wheel follow the pointer.

- `Ctrl+Alt+P`: bring the pointer back (works on both computers).
- To close it: right-click the tray icon > Exit.
- Left-click the icon to open the settings and status window.

## What it does

- Mouse and keyboard between the two computers, with no video sharing.
- Shared clipboard: text, images, files and folders. If it is 500 MB or more, it asks first. Files are saved in `Descargas\Yolink`.
- They find each other on the local network. You can also set the host IP by hand.
- Automatic update on startup from this repo. It verifies the download and restarts by itself. `yolink.txt` is not touched.

## If something does not work

- Run `yolink.exe diagnostico` on each computer: it tests moving the cursor and listening to the mouse.
- "no encontre al anfitrion": check that the host is open and the firewall is allowed. If it still fails, set the host IP in `ip =`.
- The pointer does not move on the other computer: try running the client as administrator.
- To see what happened, turn on Logs in the window or set `logs = si` in `yolink.txt`. It is saved in `yolink.log`.
- If Windows shows "Windows protegio tu PC" (SmartScreen), it is because the exe is not signed: More info > Run anyway.

## Settings (`yolink.txt`)

It is created next to the `.exe`. Full example in [`yolink.txt.ejemplo`](yolink.txt.ejemplo).

| Setting | Default | What it does |
| --- | --- | --- |
| `modo` | `anfitrion` | `anfitrion` (host) or `cliente` (client) |
| `segundo_plano` | `si` | `si`: tray only. `no`: normal window |
| `logs` | `no` | `si`: saves `yolink.log` |
| `portapapeles` | `si` | `si`: shares the clipboard |
| `actualizar` | `si` | `si`: checks for a new version on startup |
| `puerto` | `47800` | TCP port for mouse and keyboard |
| `puerto_descubrimiento` | `47801` | UDP port to find each other |
| `borde` | `derecha` | `izquierda`, `derecha`, `arriba` or `abajo` |
| `ip` | empty | Host IP. Empty or `auto` = find it automatically |
| `ping_por_segundo` | `500` | movements per second (1 to 1000) |
| `actualizar_url` | repo version.txt | normally no need to change it |

If the computer with the keyboard is to the left of the other one, set `borde = izquierda` on both.

Coming from version 0.5.0 (puente): on update, the exe renames itself to `yolink.exe` and the settings move from `puente.txt` to `yolink.txt` without losing anything.

## Build

With [Rust](https://rustup.rs/) installed:

```
cargo build --release
```

The `.exe` is in `target\release\yolink.exe`. The icon and version data are embedded by `build.rs` (needs `windres` or `rc.exe`). Tests are in `pruebas/nativo.rs`; code is in `src/`; the icon is in `recursos/`.

## License

Free to use. If you share it, mention the repo.
