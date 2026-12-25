//! Optional local Rich Presence. No OAuth grant, token, HTTP client or SDK.
//! One bounded watch slot and two small futures use the existing runtime.

use serde_json::{Value, json};
use std::{
    io,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::watch,
};

const APPLICATION_ID: &str = "1585936027179294732";
const MAX_FRAME: usize = 64 * 1024;
const RETRY: Duration = Duration::from_secs(15);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const UPDATE_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq)]
struct Activity {
    uri: String,
    title: String,
    artist: String,
    album: String,
    art: Option<String>,
    start: i64,
    end: i64,
}

impl Activity {
    fn from_playback(now: &crate::app::NowPlaying, unix_ms: i64) -> Option<Self> {
        if !now.playing || now.loading || now.resuming || now.title.trim().is_empty() {
            return None;
        }
        let position = now.position_ms.min(now.duration_ms);
        let start = unix_ms.saturating_sub(i64::from(position)).max(0) / 1000;
        Some(Self {
            uri: now.uri.clone(),
            title: text(&now.title),
            artist: text(&now.subtitle),
            album: text(&now.album_name),
            // Never hand Discord a local path, query credential, or arbitrary URL.
            art: now
                .art_url
                .as_deref()
                .filter(|url| {
                    url.starts_with("https://i.scdn.co/image/") && !url.contains(['?', '#', '@'])
                })
                .map(str::to_owned),
            start,
            end: start.saturating_add(i64::from(now.duration_ms) / 1000),
        })
    }

    fn same_playback(&self, other: &Self) -> bool {
        self.uri == other.uri
            && self.title == other.title
            && self.artist == other.artist
            && self.album == other.album
            && self.art == other.art
            && self.start.abs_diff(other.start) <= 2
            && self.end.abs_diff(other.end) <= 2
    }

    fn payload(&self) -> Value {
        let mut value = json!({"type":2, "details":self.title, "instance":false});
        if !self.artist.is_empty() {
            value["state"] = json!(self.artist);
        }
        if self.end > self.start {
            value["timestamps"] = json!({"start":self.start, "end":self.end});
        }
        if let Some(art) = &self.art {
            value["assets"] = json!({"large_image":art,
                "large_text":if self.album.is_empty() { &self.title } else { &self.album }});
        }
        if let Some(url) = spotify_url(&self.uri) {
            value["buttons"] = json!([{"label":"Открыть в Spotify", "url":url}]);
        }
        value
    }
}

fn text(value: &str) -> String {
    // Discord's text fields are short. Keep UTF-8 intact and remove controls.
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn spotify_url(uri: &str) -> Option<String> {
    let mut parts = uri.split(':');
    let (Some("spotify"), Some(kind @ ("track" | "episode")), Some(id), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    (id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| format!("https://open.spotify.com/{kind}/{id}"))
}

pub(crate) struct Presence {
    sender: watch::Sender<Option<Activity>>,
    task: tokio::task::JoinHandle<()>,
    last: Option<Activity>,
    next_sample: Instant,
}

impl Presence {
    pub(crate) fn spawn(runtime: &tokio::runtime::Handle) -> Self {
        let (sender, receiver) = watch::channel(None);
        Self {
            sender,
            task: runtime.spawn(run(receiver)),
            last: None,
            next_sample: Instant::now(),
        }
    }

    pub(crate) fn due(&self) -> bool {
        Instant::now() >= self.next_sample
    }

    pub(crate) fn update(&mut self, now: Option<&crate::app::NowPlaying>) {
        self.next_sample = Instant::now() + Duration::from_secs(1);
        let unix_ms = jiff::Timestamp::now().as_millisecond();
        let next = now.and_then(|now| Activity::from_playback(now, unix_ms));
        let same = match (&self.last, &next) {
            (Some(a), Some(b)) => a.same_playback(b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.last = next.clone();
            self.sender.send_replace(next);
        }
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        // Closing IPC removes this process's activity, including at real quit.
        self.task.abort();
    }
}

async fn run(mut updates: watch::Receiver<Option<Activity>>) {
    loop {
        // No discovery or polling at all until actual music starts.
        while updates.borrow_and_update().is_none() {
            if updates.changed().await.is_err() {
                return;
            }
        }
        if let Ok(stream) = connect().await
            && serve(stream, &mut updates).await.is_err()
        {
            log::debug!("Discord local presence disconnected; will retry while playing");
        }
        tokio::select! {
            _ = tokio::time::sleep(RETRY) => {},
            result = updates.changed() => { if result.is_err() { return; } },
        }
    }
}

#[cfg(windows)]
async fn connect() -> io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    for n in 0..10 {
        if let Ok(pipe) = tokio::net::windows::named_pipe::ClientOptions::new()
            .open(format!(r"\\?\pipe\discord-ipc-{n}"))
        {
            return Ok(pipe);
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

#[cfg(unix)]
async fn connect() -> io::Result<tokio::net::UnixStream> {
    let mut roots: Vec<std::path::PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .filter_map(std::env::var_os)
        .map(Into::into)
        .collect();
    roots.push("/tmp".into());
    for root in roots {
        for n in 0..10 {
            if let Ok(Ok(stream)) = tokio::time::timeout(
                WRITE_TIMEOUT,
                tokio::net::UnixStream::connect(root.join(format!("discord-ipc-{n}"))),
            )
            .await
            {
                return Ok(stream);
            }
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

async fn write_frame<W: AsyncWrite + Unpin>(
    stream: &mut W,
    opcode: u32,
    body: &[u8],
) -> io::Result<()> {
    if body.len() > MAX_FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    tokio::time::timeout(WRITE_TIMEOUT, async {
        stream.write_all(&opcode.to_le_bytes()).await?;
        stream.write_all(&(body.len() as u32).to_le_bytes()).await?;
        stream.write_all(body).await?;
        stream.flush().await
    })
    .await
    .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

async fn read_frame<R: AsyncRead + Unpin>(stream: &mut R) -> io::Result<(u32, Vec<u8>)> {
    let opcode = stream.read_u32_le().await?;
    let size = stream.read_u32_le().await? as usize;
    if size > MAX_FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; size];
    stream.read_exact(&mut body).await?;
    Ok((opcode, body))
}

async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    updates: &mut watch::Receiver<Option<Activity>>,
) -> io::Result<()> {
    write_frame(
        &mut stream,
        0,
        &serde_json::to_vec(&json!({"v":1,"client_id":APPLICATION_ID}))?,
    )
    .await?;
    let (opcode, body) = tokio::time::timeout(Duration::from_secs(3), read_frame(&mut stream))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
    if opcode != 1 || serde_json::from_slice::<Value>(&body)?["evt"] != "READY" {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let (mut reader, mut writer) = tokio::io::split(stream);
    let mut pending = true;
    let mut next_send = tokio::time::Instant::now();
    let mut nonce = 0_u64;
    loop {
        let packet = read_frame(&mut reader);
        tokio::pin!(packet);
        // Keep the read future alive across watch/timer events. Cancelling a
        // partial read_exact would lose framing when Discord splits a packet.
        loop {
            tokio::select! {
                result = &mut packet => {
                    let (opcode, body) = result?;
                    match opcode {
                        3 => write_frame(&mut writer, 4, &body).await?,
                        2 => return Err(io::ErrorKind::ConnectionAborted.into()),
                        1 if serde_json::from_slice::<Value>(&body)?["evt"] == "ERROR" => {
                            return Err(io::ErrorKind::PermissionDenied.into());
                        }
                        _ => {},
                    }
                    break;
                }
                changed = updates.changed() => {
                    if changed.is_err() { return Ok(()); }
                    pending = true;
                    // Privacy: a pause clears immediately, even during rate pacing.
                    if updates.borrow().is_none() { next_send = tokio::time::Instant::now(); }
                }
                _ = tokio::time::sleep_until(next_send), if pending => {
                    let activity = updates.borrow_and_update().as_ref().map(Activity::payload);
                    nonce = nonce.wrapping_add(1);
                    let command = json!({"cmd":"SET_ACTIVITY", "nonce":nonce.to_string(),
                        "args":{"pid":std::process::id(),"activity":activity}});
                    write_frame(&mut writer, 1, &serde_json::to_vec(&command)?).await?;
                    pending = false;
                    next_send = tokio::time::Instant::now() + UPDATE_INTERVAL;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity() -> Activity {
        Activity {
            uri: "spotify:track:0123456789abcdefghijkl".into(),
            title: "Тестовый трек".into(),
            artist: "Исполнитель".into(),
            album: "Альбом".into(),
            art: None,
            start: 100,
            end: 280,
        }
    }

    fn playback() -> crate::app::NowPlaying {
        crate::app::NowPlaying {
            local: true,
            device_name: None,
            device_kind: None,
            uri: activity().uri,
            id: None,
            title: "Трек".into(),
            artists: Vec::new(),
            subtitle: "Исполнитель".into(),
            album_name: "Альбом".into(),
            album_id: None,
            show_id: None,
            art_url: Some("https://i.scdn.co/image/cover".into()),
            art_small: None,
            duration_ms: 180_000,
            position_ms: 30_000,
            playing: true,
            loading: false,
            shuffle: false,
            repeat: crate::player::RepeatMode::Off,
            volume_percent: 50,
            can_control: true,
            can_set_volume: true,
            is_episode: false,
            resuming: false,
        }
    }

    #[test]
    fn pause_loading_and_saved_session_are_not_shared() {
        let mut now = playback();
        let active = Activity::from_playback(&now, 1_000_000).unwrap();
        assert_eq!((active.start, active.end), (970, 1150));
        assert!(active.payload()["assets"]["large_image"].is_string());
        now.playing = false;
        assert!(Activity::from_playback(&now, 1_000_000).is_none());
        now.playing = true;
        now.loading = true;
        assert!(Activity::from_playback(&now, 1_000_000).is_none());
        now.loading = false;
        now.resuming = true;
        assert!(Activity::from_playback(&now, 1_000_000).is_none());
        now.resuming = false;
        now.art_url = Some("file:///C:/private/photo.jpg".into());
        assert!(
            Activity::from_playback(&now, 1_000_000)
                .unwrap()
                .art
                .is_none()
        );
        now.art_url = Some("https://i.scdn.co/image/cover?token=secret".into());
        assert!(
            Activity::from_playback(&now, 1_000_000)
                .unwrap()
                .art
                .is_none()
        );
    }

    #[tokio::test]
    async fn reconnect_replays_latest_activity_without_another_track_change() {
        let (_sender, mut receiver) = watch::channel(Some(activity()));
        for _ in 0..2 {
            let (mut server, client) = tokio::io::duplex(4096);
            let mut updates = receiver.clone();
            let task = tokio::spawn(async move { serve(client, &mut updates).await });
            read_frame(&mut server).await.unwrap();
            write_frame(&mut server, 1, br#"{"evt":"READY"}"#)
                .await
                .unwrap();
            let (_, body) = read_frame(&mut server).await.unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap()["args"]["activity"]["type"],
                2
            );
            receiver.borrow_and_update();
            drop(server);
            assert!(task.await.unwrap().is_err());
        }
    }

    #[test]
    fn listening_payload_has_timestamps_and_only_valid_spotify_links() {
        let value = activity().payload();
        assert_eq!(value["type"], 2);
        assert_eq!(value["timestamps"]["end"], 280);
        assert_eq!(
            value["buttons"][0]["url"],
            "https://open.spotify.com/track/0123456789abcdefghijkl"
        );
        assert!(spotify_url("file:///private/song.mp3").is_none());
        assert!(spotify_url("spotify:track:../../secret").is_none());
        assert!(!value.to_string().contains("token"));
    }

    #[test]
    fn clock_jitter_does_not_resend_but_seeking_does() {
        let first = activity();
        let mut next = first.clone();
        next.start += 2;
        next.end += 2;
        assert!(first.same_playback(&next));
        next.start += 5;
        next.end += 5;
        assert!(!first.same_playback(&next));
        assert_eq!(text(&"я".repeat(200)).chars().count(), 128);
        assert_eq!(text("\nSong\t"), "Song");
    }

    #[tokio::test]
    async fn ipc_handshakes_sets_activity_answers_ping_and_clears_on_pause() {
        let (mut server, client) = tokio::io::duplex(4096);
        let (sender, mut receiver) = watch::channel(Some(activity()));
        let client = tokio::spawn(async move { serve(client, &mut receiver).await });
        let (op, data) = read_frame(&mut server).await.unwrap();
        assert_eq!(op, 0);
        assert_eq!(
            serde_json::from_slice::<Value>(&data).unwrap()["client_id"],
            APPLICATION_ID
        );
        write_frame(&mut server, 1, br#"{"evt":"READY"}"#)
            .await
            .unwrap();
        let (_, data) = read_frame(&mut server).await.unwrap();
        let command: Value = serde_json::from_slice(&data).unwrap();
        assert_eq!(command["cmd"], "SET_ACTIVITY");
        assert_eq!(command["args"]["activity"]["details"], "Тестовый трек");
        write_frame(&mut server, 3, b"ping").await.unwrap();
        assert_eq!(
            read_frame(&mut server).await.unwrap(),
            (4, b"ping".to_vec())
        );
        sender.send_replace(None);
        let (_, data) = tokio::time::timeout(Duration::from_secs(1), read_frame(&mut server))
            .await
            .unwrap()
            .unwrap();
        assert!(serde_json::from_slice::<Value>(&data).unwrap()["args"]["activity"].is_null());
        drop(sender);
        assert!(client.await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn oversized_frame_is_rejected_before_allocating_body() {
        let (mut server, mut client) = tokio::io::duplex(16);
        server.write_u32_le(1).await.unwrap();
        server.write_u32_le(u32::MAX).await.unwrap();
        assert_eq!(
            read_frame(&mut client).await.unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[tokio::test]
    async fn pause_during_a_partial_packet_keeps_ipc_framing() {
        let (mut server, client) = tokio::io::duplex(4096);
        let (sender, mut receiver) = watch::channel(Some(activity()));
        let task = tokio::spawn(async move { serve(client, &mut receiver).await });
        read_frame(&mut server).await.unwrap();
        write_frame(&mut server, 1, br#"{"evt":"READY"}"#)
            .await
            .unwrap();
        read_frame(&mut server).await.unwrap();
        let packet = [
            3_u32.to_le_bytes().as_slice(),
            4_u32.to_le_bytes().as_slice(),
            b"ping",
        ]
        .concat();
        server.write_all(&packet[..2]).await.unwrap();
        tokio::task::yield_now().await;
        sender.send_replace(None);
        let (_, data) = tokio::time::timeout(Duration::from_secs(1), read_frame(&mut server))
            .await
            .unwrap()
            .unwrap();
        assert!(serde_json::from_slice::<Value>(&data).unwrap()["args"]["activity"].is_null());
        server.write_all(&packet[2..]).await.unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), read_frame(&mut server))
                .await
                .unwrap()
                .unwrap(),
            (4, b"ping".to_vec())
        );
        drop(sender);
        assert!(task.await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn sampling_deduplicates_into_one_bounded_slot() {
        let (sender, mut receiver) = watch::channel(None);
        let mut presence = Presence {
            sender,
            task: tokio::spawn(std::future::pending::<()>()),
            last: None,
            next_sample: Instant::now(),
        };
        assert!(std::mem::size_of::<Presence>() <= 512);
        presence.update(None);
        assert!(!receiver.has_changed().unwrap());
        let mut now = playback();
        presence.update(Some(&now));
        receiver.borrow_and_update();
        presence.update(Some(&now));
        assert!(!receiver.has_changed().unwrap());
        now.playing = false;
        presence.update(Some(&now));
        assert!(receiver.has_changed().unwrap());
        assert!(receiver.borrow().is_none());
    }
}
