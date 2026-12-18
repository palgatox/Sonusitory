//! Smoke test without UI: plays a few seconds of a track and prints its lyrics.
//! Usage: `cargo run -p sonusitory-infrastructure --example smoke -- <file> [seconds] [seek_s]`
//! Without a file, it uses the first track of the cached library.

use sonusitory_domain::Lyrics;
use sonusitory_domain::ports::{AudioOutput, LibraryStore, LyricsCache, LyricsProvider};
use sonusitory_infrastructure::*;
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = AppPaths::resolve();
    let library = JsonLibraryStore::new(paths.library_file()).load();
    let mut args = std::env::args().skip(1);
    let track = match args.next() {
        Some(file) => library.into_iter().find(|t| t.path.to_string_lossy() == file).ok_or("track is not in the library")?,
        None => library.into_iter().next().ok_or("empty library: open the app first")?,
    };
    let seconds: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(3);
    let seek_to: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(30);
    println!("Pista: {} — {} ({:?})", track.artist, track.title, track.duration);

    let providers: [&dyn LyricsProvider; 3] = [&SidecarLrcProvider, &EmbeddedLyricsProvider, &LrclibProvider::default()];
    for provider in providers {
        match provider.find(&track)? {
            Some(Lyrics::Synced(lines)) => {
                println!("[{}] synced, {} lines; first: {:?}", provider.name(), lines.len(), lines.first().map(|l| &l.text))
            }
            Some(Lyrics::Plain(text)) => {
                println!("[{}] plana, {} caracteres", provider.name(), text.len())
            }
            None => println!("[{}] no lyrics", provider.name()),
        }
    }
    let _ = FileLyricsCache::new(paths.lyrics_dir()).get(&track);

    let mut output = RodioOutput::open_default()?;
    output.set_volume(if std::env::var_os("SONUSITORY_MUTE").is_some() { 0.0 } else { 0.3 });
    output.load(&track.path)?;
    output.play();
    std::thread::sleep(Duration::from_secs(seconds));
    output.seek(Duration::from_secs(seek_to))?;
    std::thread::sleep(Duration::from_millis(500));
    println!("Position after {seconds}s + seek to {seek_to}s: {:?} (finished: {})", output.position(), output.is_finished());
    Ok(())
}
