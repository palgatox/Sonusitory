use crate::action::{Action, ArtSearch, Dialog, Route, Tab};
use crate::background::Task;
use crate::covers::CoverCache;
use crate::i18n::tr;
use crate::motion;
use crate::session::Session;
use crate::settings::{NowPlayingBackground, Settings, ThemeMode};
use crate::theme::{self, Palette};
use crate::views::detail::{self, Subject};
use crate::views::now_playing::{self, LyricsStatus, NowPlayingState};
use crate::views::now_playing_bar::{self, PlayerSnapshot};
use crate::views::overlays::{self, Snackbar};
use crate::views::{Env, app_bar, dialogs, library, queue, settings as settings_view};
use crate::wallpaper;
use eframe::egui::{self, Key, Modifiers, ViewportCommand};
use sonusitory_application::{ArtworkService, Library, LibraryService, LyricsService, PlayerService, PlaylistService, search_title};
use sonusitory_domain::ports::{ArtworkCandidate, MediaCommand, MediaSession, ScanMode};
use sonusitory_domain::{Lyrics, PlayQueue, PlaylistCover, Result as DomainResult, Track};
use sonusitory_infrastructure::library_watch::LibraryWatch;
use sonusitory_infrastructure::{
    AUDIO_EXTENSIONS, AppPaths, DeezerArtwork, DiscordPresence, EmbeddedLyricsProvider, FileAlbumArtStore, FileLyricsCache,
    IMAGE_EXTENSIONS, ImportedFiles, JsonLibraryStore, JsonPlaylistStore, LocalApi, LrclibProvider, RodioOutput, SidecarLrcProvider,
    SystemMediaSession, TagArtworkProvider, TagScanner,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

const SEEK_STEP: Duration = Duration::from_secs(5);
const ROUTE_FADE: f64 = 0.22;

struct ScanJob {
    task: Task<Option<Library>>,
    progress: Arc<[AtomicUsize; 2]>,
}

/// Result of a manual cover search or download (dialog).
enum ArtJob {
    Searched(usize, Result<Vec<(ArtworkCandidate, PathBuf)>, String>),
    Saved(usize, Result<(), String>),
}

struct LyricsJob {
    path: PathBuf,
    task: Task<Option<Lyrics>>,
}

/// Composition root: builds the concrete dependencies and coordinates views and services.
pub struct SonusitoryApp {
    paths: AppPaths,
    settings: Settings,
    library_service: Arc<LibraryService>,
    lyrics_service: Arc<LyricsService>,
    playlists: PlaylistService,
    library: Library,
    player: PlayerService<RodioOutput>,
    covers: CoverCache,
    route: Route,
    history: Vec<Route>,
    route_changed_at: f64,
    search: String,
    scan: Option<ScanJob>,
    pending_scan: Option<ScanMode>,
    watcher: Option<LibraryWatch>,
    starting_watch: Option<Task<LibraryWatch>>,
    lyrics: LyricsStatus,
    lyrics_path: Option<PathBuf>,
    lyrics_job: Option<LyricsJob>,
    now_playing: NowPlayingState,
    queue_open: bool,
    queue_jump: bool,
    dialog: Option<Dialog>,
    snackbar: Option<Snackbar>,
    scrolled: bool,
    fullscreen: bool,
    applied_theme: Option<Palette>,
    /// Playlist the current playback came from (to append what gets added to it).
    playing_playlist: Option<u64>,
    cover_store: ImportedFiles,
    background_store: Arc<ImportedFiles>,
    /// Backgrounds being copied: the ones added and the names that failed.
    background_import: Option<Task<(Vec<PathBuf>, Vec<String>)>>,
    /// Current track recorded in `session.json` (rewritten when it changes).
    session_track: Option<PathBuf>,
    /// System media controls (optional: if they fail, the app keeps working).
    media: Option<Box<dyn MediaSession>>,
    /// Only while it's turned on in Settings.
    discord: Option<DiscordPresence>,
    /// Only while it's turned on in Settings; the error if it couldn't start.
    local_api: Option<Result<LocalApi, String>>,
    artwork: Arc<ArtworkService>,
    art_job: Option<Task<ArtJob>>,
    /// The open file dialog; it answers with the action to dispatch (`None` if cancelled).
    picker: Option<Task<Option<Action>>>,
    /// Automatic search for missing covers (one thread, one album at a time).
    art_requests: Sender<Track>,
    art_results: Receiver<(Track, bool)>,
    /// Albums (`Track::album_key`) queued for a cover search.
    art_pending: HashSet<String>,
}

impl SonusitoryApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let ctx = &cc.egui_ctx;
        let paths = AppPaths::resolve();
        let settings = Settings::load(&paths.settings_file());
        crate::i18n::set(settings.language);
        theme::install_fonts(ctx);
        // We use Ctrl +/− for the thumbnail size, not for egui's global zoom.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let output = RodioOutput::open_default().inspect_err(|e| {
            rfd::MessageDialog::new()
                .set_title("Sonusitory")
                .set_description(tr(
                    format!("Couldn't open the audio device:\n{e}"),
                    format!("No se pudo abrir el dispositivo de audio:\n{e}"),
                ))
                .set_level(rfd::MessageLevel::Error)
                .show();
        })?;

        let library_service = Arc::new(LibraryService::new(Box::new(TagScanner), Box::new(JsonLibraryStore::new(paths.library_file()))));
        let lyrics_service = Arc::new(LyricsService::new(
            vec![Box::new(SidecarLrcProvider), Box::new(EmbeddedLyricsProvider)],
            vec![Box::new(LrclibProvider::default())],
            Box::new(FileLyricsCache::new(paths.lyrics_dir())),
        ));
        let playlists = PlaylistService::new(Box::new(JsonPlaylistStore::new(paths.playlists_file())));
        let library = library_service.load_cached();
        let cover_store = ImportedFiles::new(paths.playlist_covers_dir());
        let background_store = Arc::new(ImportedFiles::new(paths.backgrounds_dir()));
        let album_art = FileAlbumArtStore::new(paths.album_art_dir());
        let artwork = Arc::new(ArtworkService::new(Box::new(DeezerArtwork::default()), Box::new(album_art.clone())));
        let (art_requests, art_results) = spawn_art_fetcher(ctx, artwork.clone());

        let mut app = Self {
            covers: CoverCache::new(ctx, Arc::new(TagArtworkProvider::new(album_art))),
            player: PlayerService::new(output, settings.volume),
            route: Route::Library(settings.tab),
            library_service,
            lyrics_service,
            playlists,
            library,
            paths,
            settings,
            history: Vec::new(),
            route_changed_at: 0.0,
            search: String::new(),
            scan: None,
            pending_scan: None,
            watcher: None,
            starting_watch: None,
            lyrics: LyricsStatus::Idle,
            lyrics_path: None,
            lyrics_job: None,
            now_playing: NowPlayingState::default(),
            queue_open: false,
            queue_jump: false,
            dialog: None,
            snackbar: None,
            scrolled: false,
            fullscreen: false,
            applied_theme: None,
            playing_playlist: None,
            cover_store,
            background_store,
            background_import: None,
            session_track: None,
            media: None,
            discord: None,
            local_api: None,
            artwork,
            art_job: None,
            picker: None,
            art_requests,
            art_results,
            art_pending: HashSet::new(),
        };
        app.sync_theme(ctx);
        // Rescan on launch (in the background) to pick up changes on disk.
        app.watch_folders(ctx);
        app.media = media_session(cc, &app.paths);
        app.restore_session();
        app.open_startup_files();
        #[cfg(debug_assertions)]
        app.apply_debug_start_route(ctx);
        Ok(app)
    }

    /// Reloads the last queue, paused at the start of the track.
    fn restore_session(&mut self) {
        let session = Session::load(&self.paths.session_file());
        let (library, service) = (&self.library, &self.library_service);
        let find =
            |path: &std::path::Path| library.track_index(path).map(|i| library.tracks[i].clone()).or_else(|| service.read_file(path));
        let Some((tracks, cursor)) = session.resolve(find) else { return };
        match self.player.restore(tracks, cursor) {
            Ok(()) => {
                self.playing_playlist = session.playlist;
                self.session_track = self.player.current().map(|t| t.path.clone());
            }
            Err(e) => eprintln!("couldn't restore the session: {e}"),
        }
    }

    /// Current state for `session.json`; empty if nothing is playing (nothing to restore).
    fn current_session(&self) -> Session {
        if self.player.current().is_none() {
            return Session::default();
        }
        Session {
            queue: self.player.queue.ordered().map(|t| t.path.clone()).collect(),
            cursor: self.player.queue.cursor(),
            playlist: self.playing_playlist,
        }
    }

    fn save_session(&self) {
        self.current_session().save(&self.paths.session_file());
    }

    /// Files passed on the command line (Explorer's "Open with…"): they get played.
    fn open_startup_files(&mut self) {
        let tracks: Vec<Track> =
            std::env::args_os().skip(1).map(PathBuf::from).filter_map(|f| self.library_service.read_file(&f)).collect();
        if !tracks.is_empty()
            && let Err(e) = self.player.play_tracks(tracks, 0)
        {
            eprintln!("couldn't play: {e}");
        }
    }

    /// Debug only: `SONUSITORY_START=tracks|artists|genres|playlists|settings|now-playing|album:N|album-art:N|artist:N`.
    #[cfg(debug_assertions)]
    fn apply_debug_start_route(&mut self, ctx: &egui::Context) {
        let Ok(start) = std::env::var("SONUSITORY_START") else { return };
        let (kind, n) = start.split_once(':').map_or((start.as_str(), 0), |(k, n)| (k, n.parse().unwrap_or(0)));
        self.route = match kind {
            "tracks" => Route::Library(Tab::Tracks),
            "artists" => Route::Library(Tab::Artists),
            "genres" => Route::Library(Tab::Genres),
            "playlists" => Route::Library(Tab::Playlists),
            "settings" => Route::Settings,
            "now-playing" => Route::NowPlaying,
            "add-background" => {
                // Files taken from the `SONUSITORY_BACKGROUNDS` path list.
                let files = std::env::var_os("SONUSITORY_BACKGROUNDS").unwrap_or_default();
                self.dispatch(ctx, Action::BackgroundsChosen(std::env::split_paths(&files).collect()));
                Route::Settings
            }
            "album" => Route::Album(n),
            "album-art" => {
                self.dispatch(ctx, Action::SearchAlbumArt { album: n, query: None });
                Route::Album(n)
            }
            "cover-editor" => {
                if let Some(cover) = self.playlists.get(n as u64).and_then(|p| p.cover.clone()) {
                    self.dialog = Some(Dialog::PlaylistCover { id: n as u64, cover, has_saved_cover: true });
                }
                Route::Library(Tab::Playlists)
            }
            "new-playlist" => {
                self.dialog = Some(Dialog::NewPlaylist { name: String::new(), tracks: Vec::new() });
                self.route
            }
            "artist" => Route::Artist(n),
            "playlist" => Route::Playlist(n as u64),
            "queue" => {
                self.queue_open = true;
                self.route
            }
            _ => self.route,
        };
        if let Ok(query) = std::env::var("SONUSITORY_SEARCH") {
            self.search = query;
        }
        if std::env::var_os("SONUSITORY_MUTE").is_some() {
            // Doesn't touch `settings.volume`: it isn't persisted.
            self.player.set_volume(0.0);
        }
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        crate::i18n::set(self.settings.language);
        let dark = match self.settings.theme_mode {
            ThemeMode::Dark | ThemeMode::Black => true,
            ThemeMode::Light => false,
            ThemeMode::System => ctx.system_theme().is_none_or(|t| t == egui::Theme::Dark),
        };
        // Debug only: force a theme for screenshots without touching saved settings.
        let forced = if cfg!(debug_assertions) { std::env::var("SONUSITORY_THEME").ok() } else { None };
        let (mode, dark) = match forced.as_deref() {
            Some("light") => (ThemeMode::Light, false),
            Some("black") => (ThemeMode::Black, true),
            _ => (self.settings.theme_mode, dark),
        };
        let seed = theme::seed_color(self.settings.accent);
        let palette = match mode {
            ThemeMode::Black if dark => Palette::black(seed),
            _ => Palette::from_seed(seed, dark),
        };
        if self.applied_theme != Some(palette) {
            theme::apply(ctx, palette);
            self.applied_theme = Some(palette);
        }
    }

    fn watch_folders(&mut self, ctx: &egui::Context) {
        self.watcher = None;
        self.starting_watch = None;
        if self.settings.watch_folders && !self.settings.folders.is_empty() {
            let roots = self.settings.folders.clone();
            let repaint = ctx.clone();
            self.starting_watch = Some(Task::spawn(ctx, move || LibraryWatch::new(&roots, move || repaint.request_repaint())));
        }
        self.request_scan(ScanMode::Check);
        ctx.request_repaint();
    }

    fn request_scan(&mut self, mode: ScanMode) {
        if !matches!(self.pending_scan, Some(ScanMode::Full)) {
            self.pending_scan = Some(mode);
        }
    }

    fn poll_scan(&mut self, ctx: &egui::Context) {
        if let Some(watcher) = self.starting_watch.as_ref().and_then(Task::poll) {
            self.starting_watch = None;
            self.watcher = Some(watcher);
        }
        if self.scan.is_some() || self.starting_watch.is_some() {
            return;
        }
        let Some(mode) = self.pending_scan.take().or_else(|| self.watcher.as_ref()?.poll(|delay| ctx.request_repaint_after(delay))) else {
            return;
        };
        let progress: Arc<[AtomicUsize; 2]> = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
        let (service, folders, counter, repaint) =
            (self.library_service.clone(), self.settings.folders.clone(), progress.clone(), ctx.clone());
        let task = Task::spawn(ctx, move || {
            service.rescan(&folders, mode, &|done, total| {
                counter[0].store(done, Ordering::Relaxed);
                counter[1].store(total, Ordering::Relaxed);
                repaint.request_repaint();
            })
        });
        self.scan = Some(ScanJob { task, progress });
    }

    /// Shows the playing song on Discord; paused or turned off, nothing.
    fn sync_discord(&mut self) {
        if !self.settings.discord_presence {
            self.discord = None;
            return;
        }
        let artwork = &self.artwork;
        let discord = self.discord.get_or_insert_with(|| {
            let artwork = artwork.clone();
            DiscordPresence::new(move |track| artwork.cover_url(track))
        });
        let track = self.player.current().filter(|_| self.player.is_playing());
        discord.update(track, self.player.position(), self.player.speed(), self.settings.online_covers);
    }

    fn sync_local_api(&mut self) {
        if !self.settings.local_api {
            self.local_api = None;
            return;
        }
        let paths = &self.paths;
        let api = self.local_api.get_or_insert_with(|| {
            let artwork = Arc::new(TagArtworkProvider::new(FileAlbumArtStore::new(paths.album_art_dir())));
            LocalApi::start(LocalApi::PORT, artwork, paths.widget_dir()).map_err(|e| e.to_string())
        });
        if let Ok(api) = api {
            api.update(self.player.current(), self.player.is_playing(), self.player.position(), self.player.speed());
        }
    }

    fn scan_progress(&self) -> Option<(usize, usize)> {
        self.scan
            .as_ref()
            .map(|job| (job.progress[0].load(Ordering::Relaxed), job.progress[1].load(Ordering::Relaxed)))
            .filter(|&(done, total)| done < total)
    }

    /// Starts the lyrics lookup when the current track changes.
    fn sync_lyrics(&mut self, ctx: &egui::Context, force: bool) {
        let current = self.player.current().cloned();
        let path = current.as_ref().map(|t| t.path.clone());
        if !force && path == self.lyrics_path {
            return;
        }
        self.lyrics_path = path;
        self.lyrics_job = None;
        let Some(track) = current else {
            self.lyrics = LyricsStatus::Idle;
            return;
        };
        self.lyrics = LyricsStatus::Loading;
        let (service, online) = (self.lyrics_service.clone(), self.settings.online_lyrics);
        if force {
            service.forget(&track);
        }
        let path = track.path.clone();
        let task = Task::spawn(ctx, move || service.find(&track, online));
        self.lyrics_job = Some(LyricsJob { path, task });
    }

    /// Queues albums shown without a cover and refreshes the ones that got one.
    fn sync_album_art(&mut self) {
        for path in self.covers.take_missing() {
            let Some(track) = self.library.track_index(&path).map(|i| &self.library.tracks[i]) else { continue };
            if self.settings.online_covers && self.art_pending.insert(track.album_key()) {
                let _ = self.art_requests.send(track.clone());
            }
        }
        while let Ok((track, found)) = self.art_results.try_recv() {
            self.art_pending.remove(&track.album_key());
            if found {
                self.forget_album_art(&track.path);
            }
        }
    }

    /// Makes every track of the album at `path` read its cover again.
    fn forget_album_art(&mut self, path: &Path) {
        let paths = match self.library.album_of(path) {
            Some(album) => self.library.album_tracks(album).into_iter().map(|t| t.path).collect(),
            None => vec![path.to_path_buf()],
        };
        self.covers.forget(&paths);
    }

    /// Opens a native file dialog on its own thread, one at a time. Blocking the UI thread
    /// instead makes Linux desktops report the app as not responding while it's open.
    fn pick(&mut self, ctx: &egui::Context, dialog: impl FnOnce() -> Option<Action> + Send + 'static) {
        if self.picker.is_none() {
            self.picker = Some(Task::spawn(ctx, dialog));
        }
    }

    fn poll_art_job(&mut self, ctx: &egui::Context) {
        let Some(result) = self.art_job.as_ref().and_then(|job| job.poll()) else { return };
        self.art_job = None;
        let (album, outcome) = match result {
            ArtJob::Searched(album, found) => (album, found.map(|r| Some(ArtSearch::Results(r)))),
            ArtJob::Saved(album, saved) => (
                album,
                saved
                    .map(|()| None)
                    .map_err(|e| tr(format!("Couldn't download the cover: {e}"), format!("No se pudo descargar la portada: {e}"))),
            ),
        };
        let Some(Dialog::AlbumArt { album: open, state, .. }) = &mut self.dialog else { return };
        if *open != album {
            return;
        }
        match outcome {
            Ok(Some(next)) => *state = next,
            Err(e) => *state = ArtSearch::Failed(e),
            Ok(None) => {
                self.dialog = None;
                if let Some(track) = self.library.album_tracks(album).first() {
                    self.forget_album_art(&track.path.clone());
                }
                self.toast(ctx, tr("Cover saved", "Portada guardada"));
            }
        }
    }

    /// Adds the backgrounds that finished copying and switches to the last one.
    fn poll_background_import(&mut self, ctx: &egui::Context) {
        let Some((added, failed)) = self.background_import.as_ref().and_then(Task::poll) else { return };
        self.background_import = None;
        if let Some(last) = added.last() {
            self.settings.now_playing_background = NowPlayingBackground::Custom(last.clone());
            self.settings.backgrounds.extend(added);
            self.save_settings();
        }
        if !failed.is_empty() {
            let names = failed.join(", ");
            self.toast(
                ctx,
                tr(
                    format!("Couldn't add {names}. Videos must be MP4 with H.264."),
                    format!("No se pudo agregar {names}. Los videos deben ser MP4 con H.264."),
                ),
            );
        }
    }

    fn poll_background(&mut self) {
        // The cover picker and its pending request refer to the current album index.
        if !matches!(self.dialog, Some(Dialog::AlbumArt { .. }))
            && let Some(library) = self.scan.as_ref().and_then(|job| job.task.poll())
        {
            self.scan = None;
            if let Some(library) = library {
                let old = std::mem::replace(&mut self.library, library);
                // Keep the open screen even if indices change.
                self.route = remap(self.route, &old, &self.library).unwrap_or(Route::Library(self.settings.tab));
                self.history = self.history.iter().filter_map(|r| remap(*r, &old, &self.library)).collect();
            }
        }
        if let Some(job) = &self.lyrics_job
            && let Some(found) = job.task.poll()
        {
            if Some(&job.path) == self.lyrics_path.as_ref() {
                self.lyrics = found.map_or(LyricsStatus::NotFound, LyricsStatus::Found);
            }
            self.lyrics_job = None;
        }
    }

    fn keyboard(&self, ctx: &egui::Context) -> Vec<Action> {
        if ctx.text_edit_focused() || self.dialog.is_some() {
            return Vec::new();
        }
        let position = self.player.position();
        let volume = self.player.volume();
        ctx.input_mut(|input| {
            let mut out = Vec::new();
            let mut on = |mods, key, action: Action| {
                if input.consume_key(mods, key) {
                    out.push(action);
                }
            };
            on(Modifiers::NONE, Key::Space, Action::TogglePlay);
            on(Modifiers::COMMAND, Key::ArrowRight, Action::Next);
            on(Modifiers::COMMAND, Key::ArrowLeft, Action::Previous);
            on(Modifiers::SHIFT, Key::ArrowRight, Action::Seek(position + SEEK_STEP));
            on(Modifiers::SHIFT, Key::ArrowLeft, Action::Seek(position.saturating_sub(SEEK_STEP)));
            on(Modifiers::COMMAND, Key::ArrowUp, Action::SetVolume((volume + 0.05).min(1.0)));
            on(Modifiers::COMMAND, Key::ArrowDown, Action::SetVolume((volume - 0.05).max(0.0)));
            on(Modifiers::COMMAND, Key::L, Action::Navigate(Route::NowPlaying));
            on(Modifiers::NONE, Key::F11, Action::ToggleFullscreen);
            on(Modifiers::NONE, Key::Escape, Action::Back);
            out
        })
    }

    fn toast(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        self.snackbar = Some(Snackbar::new(text, ctx.input(|i| i.time)));
    }

    fn navigate(&mut self, ctx: &egui::Context, route: Route) {
        if route == self.route {
            return;
        }
        if let Route::Library(tab) = route {
            self.settings.tab = tab;
            if matches!(self.route, Route::Library(_)) {
                // Switching tabs doesn't push history.
                self.route = route;
                self.route_changed_at = ctx.input(|i| i.time);
                return;
            }
        }
        self.history.push(self.route);
        self.route = route;
        self.route_changed_at = ctx.input(|i| i.time);
    }

    fn dispatch(&mut self, ctx: &egui::Context, action: Action) {
        let result: DomainResult<()> = match action {
            Action::Play { tracks, start, playlist } => {
                self.playing_playlist = playlist;
                self.player.play_tracks(tracks, start).map(|_| self.player.set_shuffle(false))
            }
            Action::Shuffle { tracks, playlist } => {
                self.playing_playlist = playlist;
                let start = (ctx.input(|i| i.time) * 1000.0) as usize % tracks.len().max(1);
                self.player.play_tracks(tracks, start).map(|_| self.player.set_shuffle(true))
            }
            Action::PlayNext(tracks) => {
                let n = tracks.len();
                let r = self.player.play_next(tracks);
                self.toast(
                    ctx,
                    if n == 1 {
                        tr("Playing next", "Se reproducirá a continuación").to_string()
                    } else {
                        tr(format!("{n} songs playing next"), format!("{n} canciones a continuación"))
                    },
                );
                r
            }
            Action::Enqueue(tracks) => {
                let n = tracks.len();
                let r = tracks.into_iter().try_for_each(|t| self.player.enqueue(t));
                self.toast(
                    ctx,
                    if n == 1 {
                        tr("Added to the queue", "Agregada a la cola").to_string()
                    } else {
                        tr(format!("{n} songs added to the queue"), format!("{n} canciones agregadas a la cola"))
                    },
                );
                r
            }
            Action::JumpInQueue(i) => self.player.jump(i),
            Action::RemoveFromQueue(i) => self.player.remove_from_queue(i),
            Action::TogglePlay => self.player.toggle(),
            Action::Next => self.player.next_track(),
            Action::Previous => self.player.previous_track(),
            Action::Seek(position) => self.player.seek(position),
            Action::SetVolume(volume) => {
                self.player.set_volume(volume);
                self.settings.volume = self.player.volume();
                Ok(())
            }
            Action::ToggleMute => {
                self.player.toggle_mute();
                Ok(())
            }
            Action::SetSpeed(speed) => {
                self.player.set_speed(speed);
                Ok(())
            }
            Action::ToggleShuffle => {
                self.player.set_shuffle(!self.player.queue.shuffle());
                Ok(())
            }
            Action::CycleRepeat => {
                self.player.cycle_repeat();
                Ok(())
            }
            Action::Navigate(route) => {
                self.navigate(ctx, route);
                Ok(())
            }
            Action::Back => {
                if self.dialog.is_some() {
                    self.dialog = None;
                } else if self.queue_open {
                    self.queue_open = false;
                } else if let Some(previous) = self.history.pop() {
                    self.route = previous;
                    self.route_changed_at = ctx.input(|i| i.time);
                } else if !self.search.is_empty() {
                    self.search.clear();
                }
                Ok(())
            }
            Action::GoToAlbumOf(path) => {
                match self.library.album_of(&path) {
                    Some(album) => self.navigate(ctx, Route::Album(album)),
                    None => self.toast(ctx, tr("This song isn't in your library", "Esta canción no está en tu biblioteca")),
                }
                Ok(())
            }
            Action::GoToArtist(name) => {
                match self.library.artist_named(&name) {
                    Some(artist) => self.navigate(ctx, Route::Artist(artist)),
                    None => self.toast(
                        ctx,
                        tr(
                            format!("“{name}” has no albums of their own in your library"),
                            format!("«{name}» no tiene álbumes propios en tu biblioteca"),
                        ),
                    ),
                }
                Ok(())
            }
            Action::ShowInFolder(path) => {
                show_in_folder(&path);
                Ok(())
            }
            Action::CopyToClipboard(text) => {
                ctx.copy_text(text);
                self.toast(ctx, tr("Address copied", "Dirección copiada"));
                Ok(())
            }
            Action::CustomizeWidget => LocalApi::export_widget(&self.paths.widget_dir()).map(|file| show_in_folder(&file)),
            Action::OpenFile => {
                self.pick(ctx, || {
                    rfd::FileDialog::new()
                        .set_title(tr("Open audio files", "Abrir archivos de audio"))
                        .add_filter("Audio", AUDIO_EXTENSIONS)
                        .pick_files()
                        .map(Action::PlayFiles)
                });
                Ok(())
            }
            Action::PlayFiles(files) => {
                let tracks: Vec<Track> = files.iter().filter_map(|f| self.library_service.read_file(f)).collect();
                self.playing_playlist = None;
                if tracks.is_empty() { Ok(()) } else { self.player.play_tracks(tracks, 0) }
            }
            Action::ToggleQueue => {
                self.queue_open = !self.queue_open;
                self.queue_jump = self.queue_open;
                Ok(())
            }
            Action::ToggleFullscreen => {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
                if self.fullscreen && self.route != Route::NowPlaying {
                    self.navigate(ctx, Route::NowPlaying);
                }
                Ok(())
            }
            Action::OpenDialog(dialog) => {
                self.dialog = Some(dialog);
                Ok(())
            }
            Action::CloseDialog => {
                self.dialog = None;
                Ok(())
            }
            Action::CreatePlaylist { name, tracks } => {
                self.dialog = None;
                let paths: Vec<PathBuf> = tracks.iter().map(|t| t.path.clone()).collect();
                self.playlists.create(&name).and_then(|id| self.playlists.add(id, paths)).map(|_| {
                    self.toast(ctx, tr(format!("Playlist “{}” created", name.trim()), format!("Playlist «{}» creada", name.trim())))
                })
            }
            Action::AddToPlaylist { id, tracks } => {
                let paths = tracks.iter().map(|t| t.path.clone()).collect();
                let name = self.playlists.get(id).map(|p| p.name.clone()).unwrap_or_default();
                self.playlists.add(id, paths).and_then(|added| {
                    let msg = match added.len() {
                        0 => tr(format!("Already in “{name}”"), format!("Ya estaban en «{name}»")),
                        1 => tr(format!("Added to “{name}”"), format!("Agregada a «{name}»")),
                        n => tr(format!("{n} songs added to “{name}”"), format!("{n} canciones agregadas a «{name}»")),
                    };
                    self.toast(ctx, msg);
                    // If that playlist is the one playing, the new songs join playback.
                    let new_tracks = tracks_to_extend(self.playing_playlist, id, self.player.current().is_some(), &tracks, &added);
                    new_tracks.into_iter().try_for_each(|t| self.player.enqueue(t))
                })
            }
            Action::EditPlaylistCover(id) => {
                match self.playlists.get(id).and_then(|p| p.cover.clone()) {
                    Some(cover) => self.dialog = Some(Dialog::PlaylistCover { id, cover, has_saved_cover: true }),
                    None => self.pick(ctx, move || pick_image().map(|image| Action::CoverImageChosen { id, image })),
                }
                Ok(())
            }
            Action::PickCoverImage => {
                if let Some(Dialog::PlaylistCover { id, .. }) = self.dialog {
                    self.pick(ctx, move || pick_image().map(|image| Action::CoverImageChosen { id, image }));
                }
                Ok(())
            }
            Action::CoverImageChosen { id, image } => {
                match &mut self.dialog {
                    Some(Dialog::PlaylistCover { id: open, cover, .. }) if *open == id => *cover = PlaylistCover::new(image),
                    _ => self.dialog = Some(Dialog::PlaylistCover { id, cover: PlaylistCover::new(image), has_saved_cover: false }),
                }
                Ok(())
            }
            Action::SetPlaylistCover { id, cover } => {
                self.dialog = None;
                let imported = match cover {
                    // The chosen image is copied to the app folder (the original may move).
                    Some(c) if !self.cover_store.owns(&c.image) => {
                        self.cover_store.import(&format!("playlist-{id}"), &c.image).map(|image| Some(PlaylistCover { image, ..c }))
                    }
                    other => Ok(other),
                };
                imported.and_then(|cover| {
                    let removed = cover.is_none();
                    let new_image = cover.as_ref().map(|c| c.image.clone());
                    let previous = self.playlists.set_cover(id, cover)?;
                    if let Some(old) = previous.filter(|old| Some(&old.image) != new_image.as_ref()) {
                        self.cover_store.discard(&old.image);
                    }
                    self.toast(
                        ctx,
                        if removed {
                            tr("Cover collage restored", "Se restauró el collage de portadas")
                        } else {
                            tr("Cover updated", "Portada actualizada")
                        },
                    );
                    Ok(())
                })
            }
            Action::SearchAlbumArt { album, query } => {
                if let Some(track) = self.library.album_tracks(album).into_iter().next() {
                    let query = query.unwrap_or_else(|| search_title(&self.library.albums[album].title).to_string());
                    let has_downloaded = self.artwork.has_downloaded(&track);
                    self.dialog = Some(Dialog::AlbumArt { album, query: query.clone(), state: ArtSearch::Searching, has_downloaded });
                    let (artwork, dir) = (self.artwork.clone(), self.paths.art_thumbnails_dir());
                    let track = Track { album: query, ..track };
                    self.art_job = Some(Task::spawn(ctx, move || ArtJob::Searched(album, search_with_thumbnails(&artwork, &track, &dir))));
                }
                Ok(())
            }
            Action::ChooseAlbumArt { album, candidate } => {
                if let Some(track) = self.library.album_tracks(album).into_iter().next() {
                    if let Some(Dialog::AlbumArt { state, .. }) = &mut self.dialog {
                        *state = ArtSearch::Saving;
                    }
                    let artwork = self.artwork.clone();
                    self.art_job =
                        Some(Task::spawn(ctx, move || ArtJob::Saved(album, artwork.choose(&track, &candidate).map_err(|e| e.to_string()))));
                }
                Ok(())
            }
            Action::ResetAlbumArt(album) => {
                self.dialog = None;
                if let Some(track) = self.library.album_tracks(album).into_iter().next() {
                    self.artwork.reset(&track);
                    self.forget_album_art(&track.path);
                    self.toast(ctx, tr("Downloaded cover removed", "Se quitó la portada descargada"));
                }
                Ok(())
            }
            Action::RemoveFromPlaylist { id, position } => self.playlists.remove_track(id, position),
            Action::MovePlaylistTrack { id, from, to } => self.playlists.move_track(id, from, to).map(|_| {
                // If that playlist is the one playing (without shuffle), the queue follows the new order.
                if self.playing_playlist == Some(id)
                    && !self.player.queue.shuffle()
                    && let Some(playlist) = self.playlists.get(id)
                {
                    sync_queue_move(&mut self.player.queue, &playlist.tracks, to);
                }
            }),
            Action::RenamePlaylist { id, name } => {
                self.dialog = None;
                self.playlists.rename(id, &name)
            }
            Action::DeletePlaylist(id) => {
                self.dialog = None;
                if self.route == Route::Playlist(id) {
                    self.route = self.history.pop().unwrap_or(Route::Library(Tab::Playlists));
                }
                self.history.retain(|r| *r != Route::Playlist(id));
                if self.playing_playlist == Some(id) {
                    self.playing_playlist = None;
                }
                if let Some(cover) = self.playlists.get(id).and_then(|p| p.cover.clone()) {
                    self.cover_store.discard(&cover.image);
                }
                self.playlists.delete(id).map(|_| self.toast(ctx, tr("Playlist deleted", "Playlist eliminada")))
            }
            Action::AddFolder => {
                self.pick(ctx, || {
                    rfd::FileDialog::new()
                        .set_title(tr("Choose a music folder", "Elige una carpeta de música"))
                        .pick_folder()
                        .map(Action::FolderChosen)
                });
                Ok(())
            }
            Action::FolderChosen(folder) => {
                if !self.settings.folders.contains(&folder) {
                    self.settings.folders.push(folder);
                    self.save_settings();
                    self.watch_folders(ctx);
                }
                Ok(())
            }
            Action::RemoveFolder(i) => {
                if i < self.settings.folders.len() {
                    self.settings.folders.remove(i);
                    self.save_settings();
                    self.watch_folders(ctx);
                }
                Ok(())
            }
            Action::Rescan | Action::Refresh => {
                // Reattach notifications for drives reconnected since startup.
                self.watch_folders(ctx);
                if matches!(action, Action::Rescan) {
                    self.request_scan(ScanMode::Full);
                }
                Ok(())
            }
            Action::UpdateSettings(next) => {
                let online_changed = next.online_lyrics != self.settings.online_lyrics;
                let watch_changed = next.watch_folders != self.settings.watch_folders;
                self.settings = *next;
                if watch_changed {
                    self.watch_folders(ctx);
                }
                self.sync_theme(ctx);
                self.save_settings();
                if online_changed && matches!(self.lyrics, LyricsStatus::NotFound) {
                    self.sync_lyrics(ctx, true);
                }
                Ok(())
            }
            Action::AddBackgrounds => {
                self.pick(ctx, || {
                    rfd::FileDialog::new()
                        .set_title(tr("Choose images or videos", "Elige imágenes o videos"))
                        .add_filter(
                            tr("Images and videos", "Imágenes y videos"),
                            &[&wallpaper::IMAGE_EXTENSIONS[..], &wallpaper::VIDEO_EXTENSIONS[..]].concat(),
                        )
                        .pick_files()
                        .map(Action::BackgroundsChosen)
                });
                Ok(())
            }
            Action::BackgroundsChosen(files) => {
                if self.background_import.is_none() {
                    let store = self.background_store.clone();
                    self.background_import = Some(Task::spawn(ctx, move || import_backgrounds(&store, &files)));
                }
                Ok(())
            }
            Action::RemoveBackground(path) => {
                self.settings.backgrounds.retain(|b| *b != path);
                if self.settings.now_playing_background == NowPlayingBackground::Custom(path.clone()) {
                    self.settings.now_playing_background = NowPlayingBackground::default();
                }
                self.save_settings();
                self.background_store.discard(&path);
                self.background_store.discard(&wallpaper::thumbnail_path(&path));
                Ok(())
            }
            Action::RefreshLyrics => {
                self.sync_lyrics(ctx, true);
                Ok(())
            }
            Action::ShiftLyrics(ms) => {
                if let Some(key) = self.player.current().map(Track::key) {
                    let offset = self.settings.lyrics_offsets.entry(key.clone()).or_insert(0);
                    *offset += ms;
                    if *offset == 0 {
                        self.settings.lyrics_offsets.remove(&key);
                    }
                    self.save_settings();
                }
                Ok(())
            }
        };
        if let Err(e) = result {
            self.toast(ctx, format!("Error: {e}"));
        }
    }

    fn save_settings(&self) {
        self.settings.save(&self.paths.settings_file());
    }

    fn title_for(&self, env: &Env) -> Option<String> {
        match self.route {
            Route::Album(i) => detail::title(Subject::Album(i), env),
            Route::Artist(i) => detail::title(Subject::Artist(i), env),
            Route::Genre(i) => detail::title(Subject::Genre(i), env),
            Route::Playlist(id) => detail::title(Subject::Playlist(id), env),
            Route::Settings => Some(tr("Settings", "Ajustes").into()),
            Route::Library(_) | Route::NowPlaying => None,
        }
    }
}

fn snapshot<'a>(player: &'a PlayerService<RodioOutput>, queue_open: bool) -> PlayerSnapshot<'a> {
    PlayerSnapshot {
        current: player.current(),
        position: player.position(),
        playing: player.is_playing(),
        volume: player.volume(),
        speed: player.speed(),
        shuffle: player.queue.shuffle(),
        repeat: player.queue.repeat,
        queue_open,
        has_next: player.current().is_some() && player.queue.has_next(),
    }
}

/// Maps a route with indices from the previous library to the new one (by name).
fn remap(route: Route, old: &Library, new: &Library) -> Option<Route> {
    Some(match route {
        Route::Album(i) => {
            let a = old.albums.get(i)?;
            Route::Album(new.albums.iter().position(|b| b.title == a.title && b.artist == a.artist)?)
        }
        Route::Artist(i) => Route::Artist(new.artist_named(&old.artists.get(i)?.name)?),
        Route::Genre(i) => {
            let name = &old.genres.get(i)?.name;
            Route::Genre(new.genres.iter().position(|g| g.name.eq_ignore_ascii_case(name))?)
        }
        other => other,
    })
}

fn media_session(cc: &eframe::CreationContext<'_>, paths: &AppPaths) -> Option<Box<dyn MediaSession>> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let hwnd = match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as *mut std::ffi::c_void),
        _ => None,
    };
    let ctx = cc.egui_ctx.clone();
    let artwork = Arc::new(TagArtworkProvider::new(FileAlbumArtStore::new(paths.album_art_dir())));
    SystemMediaSession::new(hwnd, artwork, paths.media_cover_file(), move || ctx.request_repaint())
        .inspect_err(|e| eprintln!("media controls unavailable: {e}"))
        .ok()
        .map(|s| Box::new(s) as Box<dyn MediaSession>)
}

/// A single thread for automatic searches: one album at a time, without flooding the API.
fn spawn_art_fetcher(ctx: &egui::Context, artwork: Arc<ArtworkService>) -> (Sender<Track>, Receiver<(Track, bool)>) {
    let (req_tx, req_rx) = mpsc::channel::<Track>();
    let (res_tx, res_rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        for track in req_rx {
            let mut found = false;
            if artwork.should_fetch(&track) {
                // Without network it isn't marked as "not found": retried in another session.
                found = artwork.fetch_missing(&track).inspect_err(|e| eprintln!("portada online: {e}")).unwrap_or(false);
                std::thread::sleep(Duration::from_millis(200));
            }
            if res_tx.send((track, found)).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
    (req_tx, res_rx)
}

/// Cover candidates with their thumbnails downloaded in parallel to `dir`.
fn search_with_thumbnails(artwork: &ArtworkService, track: &Track, dir: &Path) -> Result<Vec<(ArtworkCandidate, PathBuf)>, String> {
    let candidates = artwork.candidates(track).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    Ok(std::thread::scope(|scope| {
        let jobs: Vec<_> = candidates
            .into_iter()
            .map(|c| {
                scope.spawn(move || {
                    let file = dir.join(format!("{}.jpg", c.id));
                    if !file.exists() {
                        std::fs::write(&file, artwork.download(&c.thumbnail_url).ok()?).ok()?;
                    }
                    Some((c, file))
                })
            })
            .collect();
        jobs.into_iter().filter_map(|job| job.join().ok().flatten()).collect()
    }))
}

/// Maps a system command to an app action.
fn media_action(command: MediaCommand, playing: bool, position: Duration) -> Option<Action> {
    Some(match command {
        MediaCommand::Toggle => Action::TogglePlay,
        MediaCommand::Play | MediaCommand::Pause | MediaCommand::Stop => {
            let wants_playing = command == MediaCommand::Play;
            if wants_playing == playing {
                return None;
            }
            Action::TogglePlay
        }
        MediaCommand::Next => Action::Next,
        MediaCommand::Previous => Action::Previous,
        MediaCommand::SeekTo(p) => Action::Seek(p),
        MediaCommand::SeekBy(ms) => Action::Seek(if ms >= 0 {
            position + Duration::from_millis(ms as u64)
        } else {
            position.saturating_sub(Duration::from_millis(ms.unsigned_abs()))
        }),
    })
}

fn import_backgrounds(store: &ImportedFiles, files: &[PathBuf]) -> (Vec<PathBuf>, Vec<String>) {
    let (mut added, mut failed) = (Vec::new(), Vec::new());
    for (i, file) in files.iter().enumerate() {
        match wallpaper::import(store, &format!("background-{i}"), file) {
            Ok(copy) => added.push(copy),
            Err(e) => {
                eprintln!("background {}: {e}", file.display());
                failed.push(file.file_name().unwrap_or_default().to_string_lossy().into_owned());
            }
        }
    }
    (added, failed)
}

fn pick_image() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr("Choose an image for the playlist", "Elige una imagen para la playlist"))
        .add_filter(tr("Images", "Imágenes"), IMAGE_EXTENSIONS)
        .pick_file()
}

/// Tracks to append to the queue: the ones just added to the playing playlist, in order.
fn tracks_to_extend(playing: Option<u64>, target: u64, has_current: bool, tracks: &[Track], added: &[PathBuf]) -> Vec<Track> {
    if playing != Some(target) || !has_current {
        return Vec::new();
    }
    tracks.iter().filter(|t| added.contains(&t.path)).cloned().collect()
}

/// Mirrors in the queue a move made in the playing playlist: the moved track goes
/// before the one that now follows it in the playlist (or after the previous one, if it ended last).
/// Works even if the queue has extra tracks added by hand.
fn sync_queue_move(queue: &mut PlayQueue, playlist: &[PathBuf], to: usize) {
    let Some(from) = playlist.get(to).and_then(|p| queue.position_of(p)) else { return };
    let next = playlist.get(to + 1).and_then(|p| queue.position_of(p));
    let prev = to.checked_sub(1).and_then(|i| playlist.get(i)).and_then(|p| queue.position_of(p));
    let target = match (next, prev) {
        (Some(next), _) => {
            if from < next {
                next - 1
            } else {
                next
            }
        }
        (None, Some(prev)) => {
            if from < prev {
                prev
            } else {
                prev + 1
            }
        }
        (None, None) => return,
    };
    queue.move_item(from, target);
}

fn show_in_folder(path: &std::path::Path) {
    // Explorer doesn't understand `"/select,C:\path with spaces"` (quotes around everything, which is what
    // `arg` produces) and opens Documents; it needs `/select,"C:\path"` verbatim.
    #[cfg(windows)]
    let result = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn()
    };
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
    if let Err(e) = result {
        eprintln!("couldn't open the folder: {e}");
    }
}

/// Applies the scroll multiplier to wheel events (lines and pixels alike).
fn scale_scroll(raw_input: &mut egui::RawInput, speed: f32) {
    for event in &mut raw_input.events {
        if let egui::Event::MouseWheel { delta, .. } = event {
            *delta *= speed;
        }
    }
}

impl eframe::App for SonusitoryApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        scale_scroll(raw_input, self.settings.scroll_speed);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background();
        self.poll_scan(ctx);
        self.poll_art_job(ctx);
        self.poll_background_import(ctx);
        self.now_playing.sync_wallpaper(ctx, &self.settings.now_playing_background);
        if let Some(chosen) = self.picker.as_ref().and_then(Task::poll) {
            self.picker = None;
            if let Some(action) = chosen {
                self.dispatch(ctx, action);
            }
        }
        self.sync_album_art();
        if let Err(e) = self.player.tick() {
            self.toast(ctx, tr(format!("Couldn't play: {e}"), format!("No se pudo reproducir: {e}")));
        }
        self.sync_lyrics(ctx, false);
        // Save the session whenever the track changes (survives a forced close).
        let current = self.player.current().map(|t| t.path.clone());
        if current != self.session_track {
            self.session_track = current;
            self.save_session();
        }
        if self.settings.theme_mode == ThemeMode::System {
            self.sync_theme(ctx);
        }
        if let Some(fullscreen) = ctx.input(|i| i.viewport().fullscreen) {
            self.fullscreen = fullscreen;
        }
        let mut actions = self.keyboard(ctx);
        if let Some(media) = &mut self.media {
            let (playing, position) = (self.player.is_playing(), self.player.position());
            actions.extend(media.poll().into_iter().filter_map(|c| media_action(c, playing, position)));
            media.update(self.player.current(), playing, position);
        }
        for action in actions {
            self.dispatch(ctx, action);
        }
        self.sync_discord();
        self.sync_local_api();
        if self.player.is_playing() || self.scan_progress().is_some() {
            ctx.request_repaint_after(Duration::from_millis(66));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.covers.begin_frame(&ctx);
        let p = theme::palette(&ctx);
        let now = ctx.input(|i| i.time);
        let mut actions = Vec::new();
        let queue_jump = std::mem::take(&mut self.queue_jump);
        let scanning = self.scan_progress();
        let snap = snapshot(&self.player, self.queue_open);
        let env = Env {
            library: &self.library,
            playlists: self.playlists.all(),
            settings: &self.settings,
            current: snap.current,
            playing: snap.playing,
        };

        if self.queue_open {
            let frame = egui::Frame::new().fill(p.surface_container_low);
            egui::Panel::right("queue").exact_size(queue::WIDTH).resizable(false).frame(frame).show(ui, |ui| {
                let ordered: Vec<&Track> = self.player.queue.ordered().collect();
                queue::show(ui, &ordered, self.player.queue.cursor(), &mut self.covers, queue_jump, &mut actions);
            });
        }

        if self.route == Route::NowPlaying {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
                let props = now_playing::Props { player: &snap, lyrics: &self.lyrics, fullscreen: self.fullscreen };
                now_playing::show(ui, &props, &env, &mut self.covers, &mut self.now_playing, &mut actions);
            });
        } else {
            // The bar hides (sliding out) when nothing is loaded.
            let shown = motion::toggle(&ctx, egui::Id::unique("now-playing-bar-visible"), snap.current.is_some(), motion::MEDIUM);
            if shown > 0.0 {
                let height = (now_playing_bar::HEIGHT * shown).round().max(1.0);
                egui::Panel::bottom("now-playing-bar").exact_size(height).show_separator_line(false).frame(egui::Frame::NONE).show(
                    ui,
                    |ui| {
                        let full = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.max_rect().width(), now_playing_bar::HEIGHT));
                        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(full));
                        bar.set_clip_rect(ui.max_rect());
                        now_playing_bar::show(&mut bar, &snap, &env, &mut self.covers, &mut actions);
                    },
                );
            }
            let title = self.title_for(&env);
            egui::Panel::top("app-bar").exact_size(app_bar::HEIGHT).frame(egui::Frame::NONE).show(ui, |ui| {
                let props = app_bar::AppBarProps {
                    route: self.route,
                    title: title.as_deref(),
                    can_go_back: !self.history.is_empty(),
                    elevated: self.scrolled,
                };
                app_bar::show(ui, &props, &mut self.search, &mut actions);
            });
            egui::CentralPanel::default().frame(egui::Frame::new().fill(p.surface)).show(ui, |ui| {
                let area = ui.max_rect();
                let fade = motion::ease_out_cubic(((now - self.route_changed_at) / ROUTE_FADE) as f32);
                if fade < 1.0 {
                    ui.set_opacity(fade);
                    ctx.request_repaint();
                }
                self.scrolled = match self.route {
                    Route::Library(_) if self.library.is_empty() && self.search.is_empty() => {
                        if overlays::empty_library(ui, scanning.is_some()) {
                            actions.push(Action::AddFolder);
                        }
                        false
                    }
                    Route::Library(tab) => library::show(ui, tab, &self.search, &env, &mut self.covers, &mut actions),
                    Route::Album(i) => detail::show(ui, Subject::Album(i), &env, &mut self.covers, &mut actions),
                    Route::Artist(i) => detail::show(ui, Subject::Artist(i), &env, &mut self.covers, &mut actions),
                    Route::Genre(i) => detail::show(ui, Subject::Genre(i), &env, &mut self.covers, &mut actions),
                    Route::Playlist(id) => detail::show(ui, Subject::Playlist(id), &env, &mut self.covers, &mut actions),
                    Route::Settings => {
                        let props = settings_view::Props {
                            settings: &self.settings,
                            scanning,
                            track_count: self.library.tracks.len(),
                            album_count: self.library.albums.len(),
                            importing_background: self.background_import.is_some(),
                            api_error: self.local_api.as_ref().and_then(|api| api.as_ref().err()).map(String::as_str),
                        };
                        settings_view::show(ui, &props, &mut self.covers, &mut actions)
                    }
                    Route::NowPlaying => false,
                };
                ui.set_opacity(1.0);
                if let Some((done, total)) = scanning {
                    overlays::scan_progress(ui, area, done, total);
                }
                if let Route::Library(tab) = self.route
                    && self.search.is_empty()
                    && !self.library.is_empty()
                    // Without playlists, the empty state already offers "New playlist".
                    && !(tab == Tab::Playlists && self.playlists.all().is_empty())
                {
                    let clicked = if tab == Tab::Playlists {
                        overlays::corner_fab(ui, area, theme::icons::ADD, Some(tr("New playlist", "Nueva playlist")), "")
                    } else {
                        scanning.is_none()
                            && overlays::corner_fab(ui, area, theme::icons::REFRESH, None, tr("Refresh library", "Actualizar biblioteca"))
                    };
                    if clicked {
                        actions.push(if tab == Tab::Playlists {
                            Action::OpenDialog(Dialog::NewPlaylist { name: String::new(), tracks: Vec::new() })
                        } else {
                            Action::Refresh
                        });
                    }
                }
                if let Some(snackbar) = &self.snackbar
                    && !snackbar.show(ui, area)
                {
                    self.snackbar = None;
                }
            });
        }

        if let Some(dialog) = &mut self.dialog {
            dialogs::show(&ctx, dialog, &mut self.covers, &mut actions);
        }
        for action in actions {
            self.dispatch(&ctx, action);
        }
    }
}

impl Drop for SonusitoryApp {
    fn drop(&mut self) {
        self.save_settings();
        self.save_session();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_speed_scales_only_wheel_events() {
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -1.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        input.events.push(egui::Event::PointerGone);
        scale_scroll(&mut input, 3.0);
        assert!(matches!(input.events[0], egui::Event::MouseWheel { delta, .. } if delta.y == -3.0));
        assert!(matches!(input.events[1], egui::Event::PointerGone));
    }

    #[test]
    fn only_new_tracks_of_the_playing_playlist_extend_the_queue() {
        let t = |p: &str| Track { path: p.into(), ..Default::default() };
        let tracks = vec![t("a"), t("b"), t("c")];
        let added = vec![PathBuf::from("c"), PathBuf::from("a")];
        let paths = |v: Vec<Track>| v.into_iter().map(|t| t.path).collect::<Vec<_>>();
        assert_eq!(paths(tracks_to_extend(Some(7), 7, true, &tracks, &added)), [PathBuf::from("a"), PathBuf::from("c")]);
        assert!(tracks_to_extend(Some(7), 8, true, &tracks, &added).is_empty(), "another playlist");
        assert!(tracks_to_extend(None, 7, true, &tracks, &added).is_empty(), "not playing a playlist");
        assert!(tracks_to_extend(Some(7), 7, false, &tracks, &added).is_empty(), "nada sonando");
    }

    #[test]
    fn queue_follows_playlist_reorder() {
        let t = |p: &str| Track { path: p.into(), title: p.into(), ..Default::default() };
        let order = |q: &PlayQueue| q.ordered().map(|t| t.title.clone()).collect::<Vec<_>>();
        let mut queue = PlayQueue::default();
        queue.set(vec![t("1"), t("2"), t("3"), t("4")], 0, 1); // "1" is playing
        queue.insert_next(vec![t("extra")]); // added by hand: 1, extra, 2, 3, 4

        // In the playlist, the third one ("3") is dragged above the first.
        let playlist: Vec<PathBuf> = ["3", "1", "2", "4"].iter().map(PathBuf::from).collect();
        sync_queue_move(&mut queue, &playlist, 0);
        assert_eq!(order(&queue), ["3", "1", "extra", "2", "4"]);
        assert_eq!(queue.current().unwrap().title, "1", "the current song keeps playing");
        assert_eq!(queue.advance(false).unwrap().title, "extra");

        // The first one moves to the end.
        let playlist: Vec<PathBuf> = ["1", "2", "4", "3"].iter().map(PathBuf::from).collect();
        sync_queue_move(&mut queue, &playlist, 3);
        assert_eq!(order(&queue), ["1", "extra", "2", "4", "3"]);
    }

    #[test]
    fn media_commands_respect_current_state() {
        let pos = Duration::from_secs(30);
        assert!(media_action(MediaCommand::Play, true, pos).is_none(), "already playing");
        assert!(matches!(media_action(MediaCommand::Pause, true, pos), Some(Action::TogglePlay)));
        assert!(matches!(media_action(MediaCommand::SeekBy(-40_000), true, pos), Some(Action::Seek(d)) if d == Duration::ZERO));
        assert!(matches!(media_action(MediaCommand::SeekBy(5_000), true, pos), Some(Action::Seek(d)) if d == Duration::from_secs(35)));
    }
}
