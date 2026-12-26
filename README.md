<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="crates/sonusitory-app/assets/brand/logo-dark.png">
    <img src="crates/sonusitory-app/assets/brand/logo-light.png" alt="Sonusitory" width="400">
  </picture>
</h1>

A local desktop music player written in Rust, with a Material Design 3 interface and **free synced lyrics**:
your own first (`.lrc` files, tags), then [LRCLIB](https://lrclib.net), an open API that needs no account or key.
Local lyrics never depend on a connection, a subscription or a trial period.

The interface is available in English and Spanish (Settings → Appearance → Language).

<p align="center">
  <a href="https://ko-fi.com/palgato"><img src="https://storage.ko-fi.com/cdn/kofi6.png?v=6" alt="Support Sonusitory on Ko-fi" height="40"></a>
</p>

![Now playing, with synced lyrics and a background taken from the cover](docs/screenshots/now-playing.jpg)

| Albums | Album |
|---|---|
| ![Album grid](docs/screenshots/albums.jpg) | ![Album page with its track list](docs/screenshots/album.jpg) |

## What it is (and isn't)

Sonusitory plays music files you already have: rips of your own CDs, purchases
from DRM-free stores, your own recordings and projects, or freely licensed music.
It doesn't stream, sell or download music. Lyrics (LRCLIB) and covers (Deezer)
are the only things it fetches online, and both can be turned off in Settings.
It only tells Discord what you're playing if you turn that on.

## Features

**Library**
- Parallel scanning (MP3, FLAC, OGG/Opus, M4A/AAC, WAV, AIFF…) with a cache for fast startup. Startup checks paths, file sizes and modification times. Only new or changed tracks need their tags read. Native folder notifications keep the library up to date while the app is open. In Settings you can turn off folder watching or reindex all songs.
- ALBUMS · SONGS · ARTISTS · GENRES · PLAYLISTS tabs. Grids are virtualized and cards zoom on hover.
- Sort by title, artist, year, date added or duration, ascending or descending. The song table sorts by clicking a column header.
- Instant search (Ctrl+F) grouped into albums, artists and songs.
- Album, artist, genre and playlist pages with a "hero" header and a gradient taken from the cover.
- Multi-disc albums are split into discs, even without disc numbers in the tags: they come from the folder name (`CD1`, `Disc 2`) or from where the track numbers start again. Your files aren't modified.
- Playlists: create, rename, delete, add from any menu and remove songs. Automatic collage of up to 4 different albums (1 full, 2 halves, 3 half + quarters, 4 in a grid) or a custom image with manual framing (drag, zoom and snapping crosshair guides). If a playlist is playing and you add songs or reorder them by dragging, playback follows the new order.
- Context menus: play, shuffle, play next, add to queue or to a playlist, go to album or artist, show in folder.

**Playback**
- Remembers the last queue: on launch the song is back in the bar, paused at the start. The bar hides itself when there is nothing left to play.
- Queue with shuffle, repeat all or one, "play next" and a side panel to jump to a song or remove it.
- Bottom bar with a shape-morphing play button, animated wavy seek bar (Material 3) with time preview, mouse-wheel volume and speed (0.5×–2×).
- Audio format shown, e.g. `FLAC • 44.1 kHz • 16 bit`.
- Stutter-free audio engine: bounded read-ahead (32 MB) and decoding on its own thread with ~2 s of buffer; the real-time audio thread only copies memory.
- System media controls: SMTC on Windows, MPRIS on Linux and macOS. Media keys and the system overlay work, with cover art.
- "Open with…" and loose files: `sonusitory.exe song.flac`, or the open-file button.

**Now playing**
- Animated gradient background from the cover colors (or a solid color) that cross-fades on song change.
- Your own backgrounds: add images (JPG, PNG, WebP, BMP) and looping videos (MP4 with H.264, without sound) in Settings, and switch between them from this screen. They're never stretched: they fill the window, or show whole over a blurred copy when the shape is too different (a vertical video on a horizontal window, or the other way around).
- Synced lyrics: the active line grows with an animation, scrolling uses a damped spring and lines fade with distance. Click a line to seek there; scroll the wheel to browse the rest.
- Per-song sync adjustment (±0.5 s) and lyrics re-search.
- Full screen (F11).

**Discord** (off by default): your profile shows "Listening to" with the song, artist, album, progress and cover while music
is playing. Turn it on in Settings → Now playing; the Discord desktop app has to be open. Covers are looked up on Deezer by
artist and album, unless online covers are off; without one, the Sonusitory logo is shown.

**Widget for OBS and local API** (off by default): see [below](#widget-and-local-api).

**Lyrics**, in this order: `.lrc` next to the song → lyrics in the tags → cache → LRCLIB. Synced lyrics are always
preferred. Downloaded lyrics are stored as readable `.lrc` files.

**Covers**, in this order: downloaded → embedded in the tags → folder image (`cover`, `folder`, `front`, `AlbumArt` or `album`, in any case, as JPG, JPEG, PNG, WebP, BMP or GIF).
Albums without a cover look one up on [Deezer](https://developers.deezer.com/api) (can be turned off in Settings), and it
is only accepted if album and artist match. On the album page, "Find cover online" shows the results to pick from.
Downloads are kept for good in the app's data folder; music files are never modified.

**Appearance**: dark, black (OLED), light or system theme. Nine accent colors: the whole Material 3 palette is generated
from a seed color. The playback controls take the cover color, the accent color or plain
white/black, and the bar can also be tinted with the cover color.

## Widget and local API

Turn it on in Settings → Now playing → Widget and local API. In OBS, add a **Browser** source with
`http://127.0.0.1:47821/widget`: cover, title, artist and progress over a transparent background, hidden when nothing is loaded.

| Address | Returns |
|---|---|
| `/now-playing` | JSON: `state` (`playing`, `paused` or `stopped`), `title`, `artist`, `album`, `album_artist`, `genre`, `year`, `track_number`, `format`, `duration_ms`, `position_ms`, `speed`, `cover`. Unknown values are `null`; when stopped there is only `state`. |
| `/cover` | The album cover (404 if there is none). |
| `/widget` | The widget. |

To make your own, press the pencil next to the address: it copies the widget's HTML to the `widget` folder (see
[User data](#user-data)) and opens it. Files you put there are served under `/widget/`. Delete `index.html` to go back to the original.

It is read-only and only reachable from this computer. Web pages from other sites can't read it, so a widget has to be
served from that folder instead of being opened as a loose file.

## Shortcuts

`Space` play/pause · `Ctrl+→/←` next/previous · `Shift+→/←` ±5 s · `Ctrl+↑/↓` volume · `Ctrl+F` search · `Ctrl+wheel` / `Ctrl+−/+` / `Ctrl+0` playlist thumbnail size ·
`Ctrl+L` now playing · `F11` full screen · `Esc` back.

## Install

Download the latest version from [Releases](https://github.com/palgatox/Sonusitory/releases).
Each release lists SHA-256 checksums in `SHA256SUMS.txt`, and the files are built from this repository's
source by [GitHub Actions](.github/workflows/release.yml).

**Windows 10/11 (x64)**

- **`…-setup.exe`**: installs for your user (no admin rights), with a Start menu entry and an uninstaller.
- **`…-portable.zip`**: just the executable; unzip it anywhere and run `sonusitory.exe`.

The executables aren't code-signed yet, so Windows SmartScreen may say "Windows protected your PC" the
first time: click **More info → Run anyway**.

**Linux (x64)**

**`…-linux-x64.tar.gz`** runs on distributions from Ubuntu 22.04 / Debian 12 / Fedora 36 onwards (glibc 2.35+),
on Wayland and X11. It needs ALSA and D-Bus, which desktop installs already have (with PulseAudio or PipeWire).
To add it to your applications menu:

```sh
tar -xzf sonusitory-v*-linux-x64.tar.gz && cd sonusitory-v*-linux-x64
install -Dm755 sonusitory ~/.local/bin/sonusitory
install -Dm644 sonusitory.desktop ~/.local/share/applications/sonusitory.desktop
install -Dm644 sonusitory.png ~/.local/share/icons/hicolor/256x256/apps/sonusitory.png
```

Updating or uninstalling never deletes your library, playlists or settings (see [User data](#user-data)).

## Build and run

On Linux, first install the ALSA and D-Bus headers (`sudo apt install pkg-config libasound2-dev libdbus-1-dev`
on Debian/Ubuntu, `sudo dnf install alsa-lib-devel dbus-devel` on Fedora).

```sh
cargo run --release -p sonusitory-app                  # run the app
cargo test --workspace                                  # tests
cargo test -p sonusitory-infrastructure -- --ignored    # tests against the real APIs (LRCLIB, Deezer)
cargo run -p sonusitory-infrastructure --example smoke -- "<path to a track>"   # audio + lyrics without UI
```

The executable ends up in `target/release/sonusitory.exe` (`sonusitory` on Linux), with fonts and icons embedded.

In debug builds, `SONUSITORY_START` (`tracks`, `artists`, `genres`, `playlists`, `settings`, `now-playing`,
`album:N`, `album-art:N`, `artist:N`, `queue`, `new-playlist`) sets the start screen. `SONUSITORY_DATA_DIR` (isolated data),
`SONUSITORY_MUTE` and `SONUSITORY_THEME=light|black` help take screenshots without touching saved settings.

## Architecture

Clean Architecture in a four-crate workspace; dependencies point towards the domain.

```
sonusitory-app ──► sonusitory-application ──► sonusitory-domain
      │                                            ▲
      └──────────► sonusitory-infrastructure ──────┘
```

| Crate | Responsibility |
|---|---|
| `sonusitory-domain` | Models (`Track`, `Lyrics`, `PlayQueue`, `Playlist`), LRC parser and **ports**: `AudioOutput`, `LibraryScanner`, `LibraryStore`, `PlaylistStore`, `LyricsProvider`, `LyricsCache`, `ArtworkProvider`, `ArtworkSearch`, `AlbumArtStore`, `MediaSession`. No I/O. |
| `sonusitory-application` | Use cases: `LibraryService` (album, artist and genre index, sorting and search), `LyricsService` (provider chain), `PlayerService` (queue + audio), `PlaylistService`, `ArtworkService`. |
| `sonusitory-infrastructure` | Adapters: lofty (tags and covers), rodio/symphonia (audio), ureq (LRCLIB, Deezer), souvlaki (system controls), JSON and disk cache, OpenH264 (video backgrounds), Discord Rich Presence, local HTTP API. |
| `sonusitory-app` | egui/eframe UI: `theme` (M3 palette generated from a seed, typography and icons), `components` (buttons, sliders, cards, table, menus), `views` (screens), `i18n` (English/Spanish). Views only **emit `Action`s** (Command pattern); `SonusitoryApp` is the composition root and the only place that mutates state. |

## User data

| | Windows | Linux |
|---|---|---|
| Settings, playlists and downloaded covers and your backgrounds (`settings.json`, `playlists.json`, `album-art/`, `backgrounds/`, `widget/`) | `%APPDATA%\Sonusitory\config\` | `~/.config/sonusitory/` |
| Library and downloaded lyrics (`library.json`, `lyrics/*.lrc`) | `%LOCALAPPDATA%\Sonusitory\cache\` | `~/.cache/sonusitory/` |

## Credits

- Lyrics: [LRCLIB](https://lrclib.net).
- Online covers: [Deezer API](https://developers.deezer.com/api).
- Video backgrounds: [OpenH264](https://github.com/cisco/openh264), © Cisco Systems, BSD 2-Clause, compiled from source.
- Typeface: [Inter](https://rsms.me/inter), SIL Open Font License 1.1 (`crates/sonusitory-app/assets/fonts/OFL.txt`).
- Icons: [Material Icons](https://fonts.google.com/icons), Apache 2.0 (`crates/sonusitory-app/assets/icons/LICENSE`).

## License

[GNU GPL v3.0 or later](LICENSE). You can use, study, share and modify Sonusitory freely; modified versions you
distribute must stay under the same license, with their source code.

## Ideas

Tag editor, equalizer, crossfade, drag to reorder the queue, floating lyrics window,
artist images.
