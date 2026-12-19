use sonusitory_domain::Track;
use std::collections::HashMap;
use std::path::Path;

/// Fills in the missing disc numbers of multi-disc albums. Tags always win; then the folder name
/// ("CD1", "Disc 2"), and last, the point where track numbers start again in file order.
pub(crate) fn infer(tracks: &mut [Track]) {
    let mut albums: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, track) in tracks.iter_mut().enumerate() {
        track.disc_number = track.disc_number.or_else(|| folder_disc(&track.path));
        albums.entry(track.album_key()).or_default().push(i);
    }
    for album in albums.values() {
        for (i, disc) in restarts(tracks, album).unwrap_or_default() {
            tracks[i].disc_number = Some(disc);
        }
    }
}

/// Disc number in the name of the folder that holds the file.
fn folder_disc(path: &Path) -> Option<u32> {
    let folder = path.parent()?.file_name()?.to_string_lossy().to_lowercase();
    let mut previous_is_marker = false;
    for word in folder.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let digits = word.trim_start_matches(|c: char| !c.is_ascii_digit());
        let marker = &word[..word.len() - digits.len()];
        let is_marker = matches!(marker, "cd" | "disc" | "disk" | "disco");
        if (is_marker || (previous_is_marker && marker.is_empty()))
            && digits.len() <= 2
            && let Ok(disc @ 1..) = digits.parse()
        {
            return Some(disc);
        }
        previous_is_marker = is_marker && digits.is_empty();
    }
    None
}

/// Disc of each track when, in file order, the track numbers are complete sequences one after
/// another (1, 2, 3…, 1, 2, 3…). Anything else is ambiguous and gives `None`.
fn restarts(tracks: &[Track], album: &[usize]) -> Option<Vec<(usize, u32)>> {
    let folder = tracks[*album.first()?].path.parent();
    let mut files = Vec::with_capacity(album.len());
    for &i in album {
        let track = &tracks[i];
        if track.disc_number.is_some() || track.path.parent() != folder {
            return None;
        }
        files.push((leading_number(&track.path)?, track.track_number?, i));
    }
    files.sort_unstable();
    if files.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return None;
    }
    let mut lengths: Vec<u32> = Vec::new();
    let mut out = Vec::with_capacity(files.len());
    for (_, number, i) in files {
        match lengths.last_mut() {
            Some(length) if number == *length + 1 => *length = number,
            _ if number == 1 => lengths.push(1),
            _ => return None,
        }
        out.push((i, lengths.len() as u32));
    }
    // One-track "discs" are more likely files that are all tagged as track 1.
    (lengths.len() > 1 && lengths.iter().all(|&length| length > 1)).then_some(out)
}

fn leading_number(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_string_lossy();
    let end = name.find(|c: char| !c.is_ascii_digit()).unwrap_or(name.len());
    name[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Discs inferred for an album given as (path, track number), in the given order.
    fn discs(files: &[(&str, u32)]) -> Vec<Option<u32>> {
        let mut tracks: Vec<Track> =
            files.iter().map(|&(path, n)| Track { path: path.into(), track_number: Some(n), ..Default::default() }).collect();
        infer(&mut tracks);
        tracks.iter().map(|t| t.disc_number).collect()
    }

    #[test]
    fn a_restart_in_file_order_starts_a_disc() {
        assert_eq!(discs(&[("a/04 d", 2), ("a/01 a", 1), ("a/03 c", 1), ("a/02 b", 2)]), [Some(2), Some(1), Some(2), Some(1)]);
    }

    #[test]
    fn ambiguous_albums_are_left_alone() {
        let untouched = |files: &[(&str, u32)]| assert!(discs(files).iter().all(Option::is_none), "{files:?}");
        untouched(&[("a/01", 1), ("a/02", 2), ("a/03", 3)]);
        untouched(&[("a/01", 1), ("a/02", 1), ("a/03", 2), ("a/04", 2)]);
        untouched(&[("a/01", 1), ("a/02", 2), ("a/03", 1), ("a/04", 3)]);
        untouched(&[("a/01", 1), ("a/02", 1), ("a/03", 1)]);
        untouched(&[("a/01 x", 1), ("a/02 x", 2), ("a/01 y", 1), ("a/02 y", 2)]);
        untouched(&[("a/x", 1), ("a/y", 2), ("a/z", 1), ("a/zz", 2)]);
        untouched(&[("a/01", 1), ("a/02", 2), ("b/03", 1), ("b/04", 2)]);
    }

    #[test]
    fn tags_win_over_folders_and_restarts() {
        let tagged = |path: &str, n, disc| Track { path: path.into(), track_number: Some(n), disc_number: disc, ..Default::default() };
        let mut tracks = [tagged("CD2/01", 1, Some(1)), tagged("CD2/02", 2, None)];
        infer(&mut tracks);
        assert_eq!(tracks.map(|t| t.disc_number), [Some(1), Some(2)]);
    }

    #[test]
    fn disc_in_the_folder_name() {
        let disc = |folder: &str| folder_disc(&Path::new(folder).join("song.flac"));
        for (folder, expected) in
            [("CD1", 1), ("CD 02", 2), ("Disc 1", 1), ("Almendra 2 - CD1", 1), ("The Wall⁄CD2", 2), ("CD 1 - Album", 1)]
        {
            assert_eq!(disc(folder), Some(expected), "{folder}");
        }
        for folder in ["ABCD 2", "Discovery 2", "2010 - Album", "CD", "CD 2001", "CD0"] {
            assert_eq!(disc(folder), None, "{folder}");
        }
    }
}
