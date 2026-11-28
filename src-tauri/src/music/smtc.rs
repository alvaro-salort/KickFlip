#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SmtcTrack {
    pub active: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app: String,
    pub is_playing: bool,
    pub cover: Option<(String, Vec<u8>)>,
    pub cover_unchanged: bool,
}

#[cfg(windows)]
pub fn read_current_smtc(source_filter: &str, last_key: Option<&str>) -> SmtcTrack {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };
    use windows::Storage::Streams::DataReader;

    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return SmtcTrack::default();
    };
    let Ok(manager) = op.get() else {
        return SmtcTrack::default();
    };

    let filter = source_filter.trim().to_ascii_lowercase();
    let session = if filter.is_empty() {
        manager.GetCurrentSession().ok()
    } else if let Ok(sessions) = manager.GetSessions() {
        (0..sessions.Size().unwrap_or(0))
            .filter_map(|i| sessions.GetAt(i).ok())
            .find(|s| {
                s.SourceAppUserModelId()
                    .map(|id| id.to_string_lossy().to_ascii_lowercase().contains(&filter))
                    .unwrap_or(false)
            })
    } else {
        None
    };

    let Some(session) = session else {
        return SmtcTrack::default();
    };

    let source_app = session
        .SourceAppUserModelId()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let is_playing = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);

    let Ok(props_op) = session.TryGetMediaPropertiesAsync() else {
        return SmtcTrack::default();
    };
    let Ok(props) = props_op.get() else {
        return SmtcTrack::default();
    };

    let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
    let artist = props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
    let album = props.AlbumTitle().map(|s| s.to_string_lossy()).unwrap_or_default();
    if title.trim().is_empty() {
        return SmtcTrack::default();
    }

    let current_key = format!("{source_app}|{title}|{artist}|{album}");
    let (cover, cover_unchanged) = if last_key == Some(current_key.as_str()) {
        (None, true)
    } else {
        let fetched = props.Thumbnail().ok().and_then(|thumb_ref| {
            let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
            let size = stream.Size().ok()?;
            if size == 0 || size > 4 * 1024 * 1024 {
                return None;
            }
            let mime = stream
                .ContentType()
                .map(|s| s.to_string_lossy())
                .unwrap_or_else(|_| String::from("image/png"));
            let reader = DataReader::CreateDataReader(&stream).ok()?;
            let loaded = reader.LoadAsync(size as u32).ok()?.get().ok()? as usize;
            if loaded == 0 || loaded > size as usize {
                return None;
            }
            let mut bytes = vec![0u8; loaded];
            reader.ReadBytes(&mut bytes).ok()?;
            Some((mime, bytes))
        });
        (fetched, false)
    };

    SmtcTrack {
        active: true,
        title,
        artist,
        album,
        source_app,
        is_playing,
        cover,
        cover_unchanged,
    }
}

#[cfg(not(windows))]
pub fn read_current_smtc(_source_filter: &str, _last_key: Option<&str>) -> SmtcTrack {
    SmtcTrack::default()
}
