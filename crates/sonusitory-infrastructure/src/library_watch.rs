use notify::{
    EventKind, RecommendedWatcher, RecursiveMode, Watcher,
    event::{AccessKind, AccessMode, ModifyKind},
};
use sonusitory_domain::ports::ScanMode;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_millis(750);

pub struct LibraryWatch {
    _watcher: Option<RecommendedWatcher>,
    pending: Arc<Mutex<Option<(Instant, ScanMode)>>>,
}

impl LibraryWatch {
    pub fn new(roots: &[PathBuf], wake: impl Fn() + Send + 'static) -> Self {
        let pending = Arc::new(Mutex::new(None));
        let changes = pending.clone();
        let result = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let mut slot = changes.lock().unwrap();
            let was_empty = slot.is_none();
            match event {
                Ok(event) if !event.need_rescan() && !event.paths.is_empty() => {
                    match event.kind {
                        EventKind::Access(AccessKind::Close(AccessMode::Write)) => (),
                        EventKind::Access(_) => return,
                        EventKind::Modify(ModifyKind::Any | ModifyKind::Data(_) | ModifyKind::Metadata(_))
                            if !event.paths.iter().any(|p| crate::scanner::is_audio(p)) =>
                        {
                            return;
                        }
                        _ => (),
                    }
                    let (at, mode) = slot.get_or_insert_with(|| (Instant::now(), ScanMode::Changed(HashSet::new())));
                    *at = Instant::now();
                    if let ScanMode::Changed(paths) = mode {
                        paths.extend(event.paths);
                    }
                }
                _ => *slot = Some((Instant::now(), ScanMode::Check)),
            }
            drop(slot);
            if was_empty {
                wake();
            }
        });
        let watcher = match result {
            Ok(mut watcher) => {
                for root in roots {
                    if let Err(e) = watcher.watch(root, RecursiveMode::Recursive) {
                        eprintln!("Cannot watch {}: {e}", root.display());
                    }
                }
                Some(watcher)
            }
            Err(e) => {
                eprintln!("Cannot watch music folders: {e}");
                None
            }
        };
        Self { _watcher: watcher, pending }
    }

    pub fn poll(&self, wake_after: impl FnOnce(Duration)) -> Option<ScanMode> {
        let mut slot = self.pending.lock().unwrap();
        let elapsed = slot.as_ref()?.0.elapsed();
        if elapsed < QUIET {
            drop(slot);
            wake_after(QUIET - elapsed);
            return None;
        }
        slot.take().map(|(_, mode)| mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires native filesystem notifications"]
    fn watches_nested_changes_and_batches_renames() {
        let root = std::env::temp_dir().join(format!("sonusitory-watch-{}", std::process::id()));
        let album = root.join("album");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&album).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let watch = LibraryWatch::new(std::slice::from_ref(&root), move || {
            let _ = tx.send(());
        });
        let wait = |expected: &[&PathBuf]| {
            rx.recv_timeout(Duration::from_secs(4)).unwrap();
            let start = Instant::now();
            loop {
                assert!(start.elapsed() < Duration::from_secs(5));
                if let Some(mode) = watch.poll(std::thread::sleep) {
                    let ScanMode::Changed(paths) = mode else { panic!("unexpected full check") };
                    assert!(expected.iter().all(|p| paths.contains(*p)), "{paths:?}");
                    break;
                }
            }
        };
        let a = album.join("a.flac");
        let b = album.join("b.flac");
        std::fs::write(&a, b"create").unwrap();
        wait(&[&a]);
        std::fs::write(&a, b"modified").unwrap();
        wait(&[&a]);
        std::fs::rename(&a, &b).unwrap();
        wait(&[&a, &b]);
        std::fs::remove_file(&b).unwrap();
        wait(&[&b]);
        drop(watch);
        std::fs::remove_dir(album).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
