use sonusitory_domain::ports::{LyricsCache, LyricsProvider};
use sonusitory_domain::{Lyrics, Track};

/// Looks up lyrics along a chain (Chain of Responsibility):
/// 1. local sources (.lrc next to the file, tags): always, with no restrictions;
/// 2. cache of remote lyrics;
/// 3. remote sources (if enabled), caching the result.
///
/// Synced lyrics are preferred: plain lyrics are only returned if no
/// source offers synced ones.
pub struct LyricsService {
    local: Vec<Box<dyn LyricsProvider>>,
    remote: Vec<Box<dyn LyricsProvider>>,
    cache: Box<dyn LyricsCache>,
}

impl LyricsService {
    pub fn new(local: Vec<Box<dyn LyricsProvider>>, remote: Vec<Box<dyn LyricsProvider>>, cache: Box<dyn LyricsCache>) -> Self {
        Self { local, remote, cache }
    }

    pub fn find(&self, track: &Track, allow_remote: bool) -> Option<Lyrics> {
        let mut fallback: Option<Lyrics> = None;

        for provider in &self.local {
            if let Some(found) = query(provider.as_ref(), track) {
                if found.is_synced() {
                    return Some(found);
                }
                fallback.get_or_insert(found);
            }
        }

        if let Some(cached) = self.cache.get(track)
            && (cached.is_synced() || fallback.is_none())
        {
            return Some(cached);
        }

        if allow_remote {
            for provider in &self.remote {
                if let Some(found) = query(provider.as_ref(), track) {
                    if let Err(e) = self.cache.put(track, &found) {
                        eprintln!("couldn't cache the lyrics: {e}");
                    }
                    if found.is_synced() || fallback.is_none() {
                        return Some(found);
                    }
                }
            }
        }
        fallback
    }

    /// Forgets the cached lyrics to force a new remote search.
    pub fn forget(&self, track: &Track) {
        self.cache.remove(track);
    }
}

fn query(provider: &dyn LyricsProvider, track: &Track) -> Option<Lyrics> {
    provider.find(track).unwrap_or_else(|e| {
        eprintln!("lyrics: {} failed: {e}", provider.name());
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonusitory_domain::Result;
    use std::sync::Mutex;

    struct Fixed(Option<&'static str>);
    impl LyricsProvider for Fixed {
        fn name(&self) -> &'static str {
            "fixed"
        }
        fn find(&self, _: &Track) -> Result<Option<Lyrics>> {
            Ok(self.0.and_then(Lyrics::parse))
        }
    }

    #[derive(Default)]
    struct MemCache(Mutex<Option<Lyrics>>);
    impl LyricsCache for MemCache {
        fn get(&self, _: &Track) -> Option<Lyrics> {
            self.0.lock().unwrap().clone()
        }
        fn put(&self, _: &Track, l: &Lyrics) -> Result<()> {
            *self.0.lock().unwrap() = Some(l.clone());
            Ok(())
        }
        fn remove(&self, _: &Track) {
            *self.0.lock().unwrap() = None;
        }
    }

    fn track() -> Track {
        Track { path: "a.mp3".into(), title: "t".into(), artist: "a".into(), ..Default::default() }
    }

    fn service(local: Option<&'static str>, remote: Option<&'static str>) -> LyricsService {
        LyricsService::new(vec![Box::new(Fixed(local))], vec![Box::new(Fixed(remote))], Box::<MemCache>::default())
    }

    #[test]
    fn local_synced_wins_without_touching_remote() {
        let s = service(Some("[00:01.00]local"), Some("[00:01.00]remote"));
        assert_eq!(s.find(&track(), true).unwrap().to_lrc(), "[00:01.00]local");
    }

    #[test]
    fn remote_synced_beats_local_plain_and_gets_cached() {
        let s = service(Some("plain local"), Some("[00:01.00]remote"));
        assert!(s.find(&track(), true).unwrap().is_synced());
        assert!(s.cache.get(&track()).is_some());
    }

    #[test]
    fn remote_disabled_returns_local_plain() {
        let s = service(Some("plain local"), Some("[00:01.00]remote"));
        assert_eq!(s.find(&track(), false), Some(Lyrics::Plain("plain local".into())));
        assert_eq!(service(None, Some("[00:01.00]r")).find(&track(), false), None);
    }
}
