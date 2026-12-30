# YtBajar

Necesita yt-dlp, ffmpeg y deno en el PATH.

## Arch Linux
    sudo pacman -S --needed rustup base-devel yt-dlp ffmpeg deno
    rustup default stable
    cargo run --release

El selector de carpeta usa xdg-desktop-portal (con el backend de tu escritorio).

## Windows (PowerShell)
    winget install Rustlang.Rustup
    winget install yt-dlp.yt-dlp
    winget install Gyan.FFmpeg
    winget install DenoLand.Deno

Abre una terminal nueva dentro del proyecto y ejecuta:

    cargo run --release

El ejecutable queda en target/release/.
