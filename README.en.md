[Espanol](README.md) | English

# puente

Use the mouse and keyboard of two computers as if they were one, over the local network. No screen sharing and nothing extra to install. Made in Rust for Windows 10 and 11.

## Quick start

1. Both computers on the same network.
2. On the computer with the keyboard and mouse (host), keep `modo = anfitrion` in `puente.txt`.
3. On the other computer (client), set `modo = cliente` in its `puente.txt`.
4. Double-click `puente.exe` on both. It runs in the background with an icon next to the clock.
5. If Windows asks about the firewall, allow it on private networks.

The pointer leaves through the right edge and appears on the other computer. The keyboard, clicks and wheel follow the pointer.

- `Ctrl+Alt+P`: bring the pointer back (works on both computers).
- To close it: right-click the tray icon > Exit.
- Left-click the icon to open the settings and status window.

## What it does

- Mouse and keyboard between the two computers, without sharing video.
- Shared clipboard: text, images, files and folders. If it is 500 MB or more, it asks first. Files are saved in `Downloads\Puente`.
- They find each other on the local network. You can also set the host IP by hand.
- Automatic update on startup from this repo. It verifies the download and restarts by itself. `puente.txt` is not touched.

## If something does not work

- Run `puente.exe diagnostico` on each computer: it tests moving the cursor and listening to the mouse.
- "Host not found": check that the host is open and the firewall is allowed. If it still fails, set the host IP in `ip =`.
- The pointer does not move on the other computer: try running the client as administrator.
- To see what happened, turn on Logs in the window or set `logs = si` in `puente.txt`. It is saved in `puente.log`.
- If Windows shows "Windows protected your PC" (SmartScreen), it is because the exe is not signed: More info > Run anyway.

## Settings (`puente.txt`)

It is created next to the `.exe`. Full example in [`puente.txt.ejemplo`](puente.txt.ejemplo).

| Setting | Default | What it does |
| --- | --- | --- |
| `modo` | `anfitrion` | `anfitrion` (host) or `cliente` (client) |
| `segundo_plano` | `si` | `si`: tray only. `no`: normal window |
| `logs` | `no` | `si`: saves `puente.log` |
| `portapapeles` | `si` | `si`: shares the clipboard |
| `actualizar` | `si` | `si`: checks for a new version on startup |
| `puerto` | `47800` | TCP port for mouse and keyboard |
| `puerto_descubrimiento` | `47801` | UDP port to find each other |
| `borde` | `derecha` | `izquierda`, `derecha`, `arriba` or `abajo` |
| `ip` | empty | Host IP. Empty or `auto` = find it automatically |
| `ping_por_segundo` | `500` | movements per second (1 to 1000) |
| `actualizar_url` | repo version.txt | normally no need to change it |

If the computer with the keyboard is to the left of the other one, set `borde = izquierda` on both.

## Build

With [Rust](https://rustup.rs/) installed:

```
cargo build --release
```

The `.exe` is in `target\release\puente.exe`. Tests are in `pruebas/nativo.rs`; code is in `src/`.

## License

Free to use. If you share it, mention the repo.
