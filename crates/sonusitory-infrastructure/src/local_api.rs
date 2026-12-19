use serde_json::{Value, json};
use sonusitory_domain::ports::ArtworkProvider;
use sonusitory_domain::{Error, Result, Track, UNKNOWN_ALBUM, UNKNOWN_ARTIST, UNKNOWN_GENRE};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const WIDGET: &str = include_str!("../assets/widget.html");
const WIDGET_INDEX: &str = "index.html";
const MAX_REQUEST: u64 = 16 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

struct Playback {
    track: Track,
    playing: bool,
    position: Duration,
    speed: f32,
    updated: Instant,
}

struct Shared {
    playback: Mutex<Option<Playback>>,
    artwork: Arc<dyn ArtworkProvider>,
    /// The user's own widget, if there is one.
    widget_dir: PathBuf,
    stopped: AtomicBool,
}

/// Read-only HTTP API with the current song, for stream widgets and other programs on this computer.
/// Only listens on the loopback address; dropping it closes the port.
pub struct LocalApi {
    address: SocketAddr,
    shared: Arc<Shared>,
    server: Option<JoinHandle<()>>,
}

impl LocalApi {
    pub const PORT: u16 = 47821;

    /// `port` 0 picks a free one.
    pub fn start(port: u16, artwork: Arc<dyn ArtworkProvider>, widget_dir: PathBuf) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(Error::new)?;
        let address = listener.local_addr().map_err(Error::new)?;
        let shared = Arc::new(Shared { playback: Mutex::new(None), artwork, widget_dir, stopped: AtomicBool::new(false) });
        let state = shared.clone();
        let server = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if state.stopped.load(Ordering::Relaxed) {
                    break;
                }
                // One thread each: browsers open connections ahead and leave them idle.
                let (Ok(stream), state) = (stream, state.clone()) else { continue };
                std::thread::spawn(move || serve(&stream, &state, address.port()));
            }
        });
        Ok(Self { address, shared, server: Some(server) })
    }

    /// Full address of one of its paths (`/widget`, `/now-playing`, `/cover`).
    pub fn url(path: &str) -> String {
        format!("http://{}:{}{path}", Ipv4Addr::LOCALHOST, Self::PORT)
    }

    /// Current state. Cheap when the song didn't change: call it every frame.
    pub fn update(&self, track: Option<&Track>, playing: bool, position: Duration, speed: f32) {
        let mut playback = self.shared.playback.lock().unwrap();
        let updated = Instant::now();
        match (&mut *playback, track) {
            (Some(p), Some(track)) if p.track.path == track.path => {
                (p.playing, p.position, p.speed, p.updated) = (playing, position, speed, updated);
            }
            (current, track) => *current = track.map(|t| Playback { track: t.clone(), playing, position, speed, updated }),
        }
    }

    /// Copies the built-in widget to `dir` to be edited, unless there is one already. Returns its path.
    pub fn export_widget(dir: &Path) -> Result<PathBuf> {
        let file = dir.join(WIDGET_INDEX);
        if !file.exists() {
            std::fs::create_dir_all(dir).map_err(Error::new)?;
            std::fs::write(&file, WIDGET).map_err(Error::new)?;
        }
        Ok(file)
    }
}

impl Drop for LocalApi {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Relaxed);
        // Wakes the thread waiting for a connection; joining it makes sure the port is free again.
        if TcpStream::connect_timeout(&self.address, Duration::from_secs(1)).is_ok()
            && let Some(server) = self.server.take()
        {
            let _ = server.join();
        }
    }
}

struct Response {
    status: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
    location: Option<&'static str>,
}

impl Response {
    fn ok(content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self { status: "200 OK", content_type, body: body.into(), location: None }
    }

    fn error(status: &'static str) -> Self {
        Self { status, content_type: "text/plain", body: status.into(), location: None }
    }
}

fn serve(stream: &TcpStream, shared: &Shared, port: u16) {
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));
    let mut lines = BufReader::new(stream.take(MAX_REQUEST)).lines().map_while(std::result::Result::ok);
    let Some(request) = lines.next() else { return };
    let headers: Vec<String> = lines.take_while(|l| !l.is_empty()).collect();
    let host = headers.iter().find_map(|h| h.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("host"))).map(|(_, v)| v.trim());
    let response = respond(&request, host, shared, port);
    let mut head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n",
        response.status,
        response.content_type,
        response.body.len()
    );
    if let Some(location) = response.location {
        head += &format!("Location: {location}\r\n");
    }
    head += "\r\n";
    let mut stream = stream;
    let body: &[u8] = if request.starts_with("HEAD ") { &[] } else { &response.body };
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body));
}

fn respond(request: &str, host: Option<&str>, shared: &Shared, port: u16) -> Response {
    // Without CORS headers web pages can't read the answers. A domain that resolves to this computer
    // would get around that (DNS rebinding), so only local names are accepted.
    if !host.is_some_and(|h| [format!("127.0.0.1:{port}"), format!("localhost:{port}")].iter().any(|l| l.eq_ignore_ascii_case(h))) {
        return Response::error("403 Forbidden");
    }
    let mut parts = request.split(' ');
    let (Some("GET" | "HEAD"), Some(target)) = (parts.next(), parts.next()) else {
        return Response::error("405 Method Not Allowed");
    };
    match target.split('?').next().unwrap_or(target) {
        "/now-playing" => {
            let state = describe(shared.playback.lock().unwrap().as_ref());
            Response::ok("application/json; charset=utf-8", state.to_string())
        }
        "/cover" => {
            // The lock isn't held while reading the file: the UI uses it every frame.
            let path = shared.playback.lock().unwrap().as_ref().map(|p| p.track.path.clone());
            path.and_then(|p| shared.artwork.artwork(&p))
                .map_or_else(|| Response::error("404 Not Found"), |image| Response::ok(image_type(&image), image))
        }
        // With the slash, so that relative links in the widget work.
        "/widget" => Response { location: Some("/widget/"), ..Response::error("302 Found") },
        path => path.strip_prefix("/widget/").map_or_else(|| Response::error("404 Not Found"), |file| widget(file, &shared.widget_dir)),
    }
}

/// File of the user's widget; without one, the built-in page.
fn widget(file: &str, dir: &Path) -> Response {
    let file = percent_decode(file);
    let file = if file.is_empty() { WIDGET_INDEX } else { &file };
    let read = || {
        // Canonical paths: neither `..` nor links get out of the folder.
        let path = dir.join(file).canonicalize().ok().filter(|p| dir.canonicalize().is_ok_and(|dir| p.starts_with(dir)))?;
        Some(Response::ok(content_type(&path), std::fs::read(path).ok()?))
    };
    match read() {
        Some(response) => response,
        None if file == WIDGET_INDEX => Response::ok("text/html; charset=utf-8", WIDGET),
        None => Response::error("404 Not Found"),
    }
}

fn describe(playback: Option<&Playback>) -> Value {
    let Some(p) = playback else { return json!({ "state": "stopped" }) };
    let t = &p.track;
    let known = |value: &str, placeholder: &str| (!value.is_empty() && value != placeholder).then(|| value.to_owned());
    let elapsed = if p.playing { p.updated.elapsed().mul_f32(p.speed) } else { Duration::ZERO };
    // Changes with the song, so that widgets know when to load it again.
    let mut id = DefaultHasher::new();
    t.path.hash(&mut id);
    json!({
        "state": if p.playing { "playing" } else { "paused" },
        "title": t.title,
        "artist": known(&t.artist, UNKNOWN_ARTIST),
        "album": known(&t.album, UNKNOWN_ALBUM),
        "album_artist": known(&t.album_artist, UNKNOWN_ARTIST),
        "genre": known(&t.genre, UNKNOWN_GENRE),
        "year": t.year,
        "track_number": t.track_number,
        "format": t.format_label(),
        "duration_ms": t.duration.as_millis() as u64,
        "position_ms": (p.position + elapsed).min(t.duration).as_millis() as u64,
        "speed": p.speed,
        "cover": format!("/cover?id={:x}", id.finish()),
    })
}

fn image_type(bytes: &[u8]) -> &'static str {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'B', b'M', ..] => "image/bmp",
        [b'R', b'I', b'F', b'F', ..] => "image/webp",
        _ => "image/jpeg",
    }
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// `%20` and the like, in file names.
fn percent_decode(text: &str) -> String {
    let (mut bytes, mut rest) = (Vec::with_capacity(text.len()), text.as_bytes());
    while let [first, tail @ ..] = rest {
        let hex = tail.get(..2).filter(|_| *first == b'%').and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        bytes.push(hex.unwrap_or(*first));
        rest = if hex.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeArt;
    impl ArtworkProvider for FakeArt {
        fn artwork(&self, _: &Path) -> Option<Vec<u8>> {
            Some(b"\x89PNG...".to_vec())
        }
    }

    fn get(api: &LocalApi, host: &str, path: &str) -> String {
        let mut stream = TcpStream::connect(api.address).unwrap();
        let host = host.replace("PORT", &api.address.port().to_string());
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        String::from_utf8_lossy(&answer).into_owned()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sonusitory-api-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn serves_the_current_song_only_to_this_computer() {
        let api = LocalApi::start(0, Arc::new(FakeArt), temp_dir("none")).unwrap();
        let local = "127.0.0.1:PORT";
        assert!(get(&api, local, "/now-playing").ends_with(r#"{"state":"stopped"}"#));
        assert!(get(&api, local, "/cover").starts_with("HTTP/1.1 404"));

        let track = Track {
            path: r"C:\Users\someone\Music\Song.flac".into(),
            title: "Song \"1\"".into(),
            artist: UNKNOWN_ARTIST.into(),
            duration: Duration::from_secs(60),
            ..Default::default()
        };
        api.update(Some(&track), false, Duration::from_secs(30), 1.0);
        let answer = get(&api, local, "/now-playing");
        let json: Value = serde_json::from_str(answer.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!((json["state"].as_str(), json["title"].as_str()), (Some("paused"), Some("Song \"1\"")));
        assert_eq!((json["position_ms"].as_u64(), json["duration_ms"].as_u64()), (Some(30_000), Some(60_000)));
        assert!(json["artist"].is_null(), "placeholders aren't data");
        assert!(!answer.contains("someone"), "file paths stay private");
        assert!(get(&api, local, "/cover?id=1").contains("image/png"));
        assert!(get(&api, "localhost:PORT", "/widget/").contains("<title>Sonusitory</title>"));
        assert!(get(&api, "evil.example:PORT", "/now-playing").starts_with("HTTP/1.1 403"), "DNS rebinding");
    }

    #[test]
    fn custom_widget_replaces_the_built_in_one_and_stays_in_its_folder() {
        let root = temp_dir("widget");
        let dir = root.join("widget");
        assert!(LocalApi::export_widget(&dir).unwrap().ends_with(WIDGET_INDEX));
        std::fs::write(dir.join(WIDGET_INDEX), "mine").unwrap();
        LocalApi::export_widget(&dir).unwrap();
        std::fs::write(dir.join("mi fondo.css"), "body{}").unwrap();
        std::fs::write(root.join("secret.txt"), "secret").unwrap();
        assert_eq!(widget("", &dir).body, b"mine", "exporting never overwrites it");
        assert_eq!(widget("mi%20fondo.css", &dir).body, b"body{}");
        for outside in ["../secret.txt", "%2e%2e/secret.txt", "..%5csecret.txt", &root.join("secret.txt").display().to_string()] {
            assert!(widget(outside, &dir).status.starts_with("404"), "{outside}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn closing_it_frees_the_port() {
        let api = LocalApi::start(0, Arc::new(FakeArt), PathBuf::new()).unwrap();
        let port = api.address.port();
        let _idle = TcpStream::connect(api.address).unwrap();
        assert!(LocalApi::start(port, Arc::new(FakeArt), PathBuf::new()).is_err(), "port in use");
        drop(api);
        assert!(LocalApi::start(port, Arc::new(FakeArt), PathBuf::new()).is_ok());
    }
}
