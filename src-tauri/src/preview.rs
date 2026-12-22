//! Keep the active downloader-created file associated with its source.
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;

// A directory is owned from before yt-dlp starts, so failed downloads, part
// files and intermediate streams have the same lifetime as the preview.
pub struct PreviewDir(PathBuf);

impl PreviewDir {
    pub fn create() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("slop-preview-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).map_err(|e| format!("Cannot create preview directory: {e}"))?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for PreviewDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Entry {
    url: String,
    path: PathBuf,
    bytes: u64,
    _dir: PreviewDir,
}

#[derive(Default)]
pub struct ActivePreview(Mutex<Vec<Entry>>);

impl ActivePreview {
    pub fn register(&self, url: String, path: PathBuf, dir: PreviewDir) {
        let bytes = path.metadata().map_or(0, |m| m.len());
        let mut cache = self.0.lock().unwrap();
        cache.retain(|entry| entry.url != url && entry.path.is_file());
        cache.push(Entry {
            url,
            path,
            bytes,
            _dir: dir,
        });
        // Keep the active file even when it alone exceeds the cache budget.
        while cache.len() > 1
            && (cache.len() > 3 || cache.iter().map(|e| e.bytes).sum::<u64>() > 1 << 30)
        {
            cache.remove(0);
        }
    }

    pub fn file(&self, url: &str) -> Option<PathBuf> {
        let mut cache = self.0.lock().unwrap();
        let index = cache
            .iter()
            .position(|e| e.url == url && e.path.is_file())?;
        let entry = cache.remove(index);
        let path = entry.path.clone();
        cache.push(entry);
        Some(path)
    }

    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

fn suitable(streams: &[serde_json::Value], height: u32, audio: bool) -> bool {
    let video = streams.iter().find(|s| s["codec_type"] == "video");
    let h = video.and_then(|s| s["height"].as_u64()).unwrap_or_default();
    h >= u64::from(height) && (!audio || streams.iter().any(|s| s["codec_type"] == "audio"))
}

pub async fn reusable(path: PathBuf, height: u32, audio: bool) -> Option<PathBuf> {
    tauri::async_runtime::spawn_blocking(move || {
        let probe = crate::proc::command("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,height",
                "-of",
                "json",
            ])
            .arg(&path)
            .output()
            .ok()?;
        if !probe.status.success() {
            return None;
        }
        let info: serde_json::Value = serde_json::from_slice(&probe.stdout).ok()?;
        suitable(info["streams"].as_array()?, height, audio).then_some(path)
    })
    .await
    .ok()
    .flatten()
}

#[derive(serde::Serialize)]
pub struct Peaks {
    values: Vec<u8>,
    interval: f64,
}

// Stereo signed 8-bit PCM at 8 kHz. Max across channels avoids phase cancellation.
// Merge adjacent buckets as needed to bound memory and IPC size for long videos.
fn peaks(mut input: impl Read) -> Peaks {
    let mut values = Vec::new();
    let mut interval = 0.01;
    let mut block = vec![0_u8; 160];
    loop {
        let mut read = 0;
        while read < block.len() {
            match input.read(&mut block[read..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => read += n,
            }
        }
        if read == 0 {
            break;
        }
        values.push(
            block[..read]
                .iter()
                .map(|b| (*b as i8).unsigned_abs())
                .max()
                .unwrap(),
        );
        if values.len() == 120_000 {
            values = values.chunks_exact(2).map(|p| p[0].max(p[1])).collect();
            interval *= 2.0;
            block.resize(block.len() * 2, 0);
        }
    }
    Peaks { values, interval }
}

fn decode(path: &Path) -> Option<Peaks> {
    let mut child = crate::proc::command("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args([
            "-map", "0:a:0", "-ac", "2", "-ar", "8000", "-f", "s8", "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let result = peaks(BufReader::new(child.stdout.take()?));
    (child.wait().ok()?.success() && !result.values.is_empty()).then_some(result)
}

#[tauri::command]
pub async fn preview_peaks(
    local: tauri::State<'_, crate::local::LocalSource>,
    active: tauri::State<'_, ActivePreview>,
    url: String,
) -> Result<Option<Peaks>, String> {
    let path = if url.starts_with("local:") {
        local.original(&url)?
    } else if let Some(path) =
        crate::source::normalize_source_url(&url).and_then(|url| active.file(&url))
    {
        path
    } else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || decode(&path))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evicts_least_recently_used_and_cleans_up() {
        let active = ActivePreview::default();
        let mut paths = Vec::new();
        for n in 0..4 {
            let dir = PreviewDir::create().unwrap();
            let path = dir.path().join("sample");
            std::fs::write(&path, "test").unwrap();
            paths.push(path.clone());
            active.register(n.to_string(), path, dir);
            if n == 2 {
                assert!(active.file("0").is_some());
            }
        }
        assert!(!paths[1].exists());
        assert!(paths[0].exists());
        active.clear();
        assert!(paths.iter().all(|p| !p.exists()));
    }

    #[test]
    fn checks_height_and_requested_audio() {
        let video = serde_json::json!({"codec_type":"video","height":720});
        let audio = serde_json::json!({"codec_type":"audio"});
        let streams = [video, audio];
        assert!(!suitable(&streams, 1080, true));
        assert!(suitable(&streams, 720, true));
        assert!(!suitable(&streams[..1], 480, true));
        assert!(suitable(&streams[..1], 480, false));
    }
    #[test]
    fn preserves_opposite_channels_and_partial_blocks() {
        let mut pcm = vec![0; 161];
        pcm[0] = 100;
        pcm[1] = 156;
        pcm[160] = 128;
        assert_eq!(peaks(pcm.as_slice()).values, vec![100, 128]);
    }
    #[test]
    #[ignore = "requires ffmpeg and ffprobe"]
    fn generated_preview() {
        let dir = PreviewDir::create().unwrap();
        let path = dir.path().join("test.mp4");
        let status = crate::proc::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=320x180:duration=1",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let active = ActivePreview::default();
        active.register("source".into(), path.clone(), dir);
        assert_eq!(active.file("other"), None);
        let waveform = decode(&path);
        let found = tauri::async_runtime::block_on(reusable(path.clone(), 180, true));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(found, Some(path));
        assert_eq!(active.file("source"), None);
        let p = waveform.unwrap();
        assert!((99..=105).contains(&p.values.len()));
        assert!(p.values.iter().any(|v| *v > 0));
    }

    #[test]
    fn bounds_long_waveforms() {
        let p = peaks(std::io::repeat(3).take(160 * 120_000 + 1));
        assert_eq!(p.interval, 0.02);
        assert_eq!(p.values.len(), 60_001);
    }
}
