//! User-selected originals are borrowed. Only generated proxies belong to the cache.
use crate::ytdlp::{PreviewResult, VideoMeta};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Default)]
pub struct LocalSource(Mutex<Option<(String, PathBuf, String)>>);

impl LocalSource {
    pub fn original(&self, key: &str) -> Result<PathBuf, String> {
        let source = self.0.lock().unwrap();
        let (_, path, id) = source
            .as_ref()
            .filter(|(k, _, _)| k == key)
            .ok_or("Reopen the local video before exporting.")?;
        if fingerprint(path)? != *id {
            return Err("The original file has changed. Reopen it before exporting.".into());
        }
        Ok(path.clone())
    }
}

fn fingerprint(path: &Path) -> Result<String, String> {
    let attributes = path
        .metadata()
        .map_err(|e| format!("Cannot open video: {e}"))?;
    if !attributes.is_file() {
        return Err("Choose a video file, not a folder.".into());
    }
    Ok(format!(
        "{}-{:?}",
        attributes.len(),
        attributes.modified().ok()
    ))
}

fn frame_rate(value: &str) -> Option<f64> {
    let (a, b) = value.split_once('/')?;
    let fps = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
    (fps.is_finite() && fps > 0.0).then_some(fps)
}

fn inspect(path: &Path) -> Result<VideoMeta, String> {
    let id = fingerprint(path)?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "mp4" | "mov" | "m4v" | "mkv" | "webm" | "avi" | "mpg" | "mpeg"
    ) {
        return Err("Choose an MP4, MOV, M4V, MKV, WebM, AVI or MPEG video.".into());
    }
    let output = crate::proc::command("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            "V:0",
            "-show_entries",
            "format=duration:stream=height,avg_frame_rate,duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("Cannot start ffprobe. Install it with FFmpeg. {e}"))?;
    if !output.status.success() {
        return Err(
            "ffprobe could not read this video. Check the file format and permissions.".into(),
        );
    }
    let data: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let video = &data["streams"][0];
    let height = video["height"]
        .as_u64()
        .filter(|h| *h > 0)
        .ok_or("No video track found.")?;
    let duration_secs = [&video["duration"], &data["format"]["duration"]]
        .into_iter()
        .filter_map(|v| v.as_str()?.parse::<f64>().ok())
        .find(|t| t.is_finite() && *t > 0.0)
        .ok_or("This video has no usable duration.")?;
    Ok(VideoMeta {
        id,
        title: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        duration_secs,
        fps: video["avg_frame_rate"].as_str().and_then(frame_rate),
        height: Some(height),
        thumbnail_url: None,
    })
}

#[derive(Serialize)]
pub struct Opened {
    key: String,
    meta: VideoMeta,
    preview: PreviewResult,
}

#[tauri::command]
pub async fn open_local(
    path: PathBuf,
    local: tauri::State<'_, LocalSource>,
) -> Result<Opened, String> {
    if !path.is_absolute() {
        return Err("Select a local file.".into());
    }
    let (path, meta) = tauri::async_runtime::spawn_blocking(move || {
        let meta = inspect(&path)?;
        Ok::<_, String>((path, meta))
    })
    .await
    .map_err(|e| e.to_string())??;
    let key = format!("local:{}", path.display());
    let preview = PreviewResult {
        mode: "file".into(),
        url_or_path: path.to_string_lossy().into_owned(),
        note: Some("Local video".into()),
    };
    *local.0.lock().unwrap() = Some((key.clone(), path, meta.id.clone()));
    Ok(Opened { key, meta, preview })
}

#[tauri::command]
pub async fn local_proxy(
    key: String,
    local: tauri::State<'_, LocalSource>,
    active: tauri::State<'_, crate::preview::ActivePreview>,
) -> Result<PreviewResult, String> {
    let original = local.original(&key)?;
    let (dir, path) = tauri::async_runtime::spawn_blocking(move || {
        let dir = crate::preview::PreviewDir::create()?;
        let path = dir.path().join("preview.mp4");
        let args = crate::export::ffmpeg_transcode_args(
            &original.to_string_lossy(),
            &path.to_string_lossy(),
            Some(720),
            true,
            None,
        );
        let status = crate::proc::command("ffmpeg")
            .args(["-nostdin", "-v", "error"])
            .args(args)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(
                "Could not make a playable preview. You can still export from the original."
                    .to_string(),
            );
        }
        Ok((dir, path))
    })
    .await
    .map_err(|e| e.to_string())??;
    let url_or_path = path.to_string_lossy().into_owned();
    active.register(key, path, dir);
    Ok(PreviewResult {
        mode: "file".into(),
        url_or_path,
        note: Some("Compatible preview".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_and_missing_video() {
        assert_eq!(frame_rate("0/0"), None);
        assert_eq!(frame_rate("24/1"), Some(24.0));
        assert!(inspect(Path::new(".")).is_err());
        assert!(LocalSource::default().original("local:unknown").is_err());
    }
    #[test]
    #[ignore = "requires ffmpeg and ffprobe"]
    fn local_video_trim_and_original_lifetime() {
        let temp = crate::preview::PreviewDir::create().unwrap();
        for variable in [false, true] {
            let input = temp.path().join("local video.mp4");
            let output = temp.path().join("trim.mp4");
            let audio = temp.path().join("audio.m4a");
            // First second is 24fps. Drop alternate frames in the second
            // half for a 12fps segment without changing presentation times.
            let filter = if variable {
                "select='lt(n,24)+not(mod(n,2))'"
            } else {
                "null"
            };
            let generated = crate::proc::command("ffmpeg")
                .args([
                    "-y",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=160x90:rate=24:duration=2",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=2",
                    "-vf",
                    filter,
                    "-fps_mode",
                    "vfr",
                    "-c:v",
                    "libx264",
                    "-c:a",
                    "aac",
                ])
                .arg(&input)
                .status()
                .unwrap();
            assert!(generated.success());
            let meta = inspect(&input).unwrap();
            assert_eq!(meta.height, Some(90));
            assert_eq!(meta.title, "local video");
            let local = LocalSource(Mutex::new(Some((
                "local:test".into(),
                input.clone(),
                meta.id,
            ))));
            let source = local.original("local:test").unwrap();
            let trim = Some((0.5, 1.5));
            let args = crate::export::ffmpeg_transcode_args(
                source.to_str().unwrap(),
                output.to_str().unwrap(),
                Some(720),
                true,
                trim,
            );
            let result = crate::proc::command("ffmpeg").args(args).output().unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let probe = crate::proc::command("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "frame=best_effort_timestamp_time",
                    "-of",
                    "json",
                ])
                .arg(&output)
                .output()
                .unwrap();
            let json: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
            let frames = json["frames"].as_array().unwrap();
            assert_eq!(frames.len(), if variable { 18 } else { 24 });
            for (i, frame) in frames.iter().enumerate() {
                let pts = frame["best_effort_timestamp_time"]
                    .as_str()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap();
                let expected = if variable && i >= 12 {
                    12 + (i - 12) * 2
                } else {
                    i
                };
                assert!(
                    (pts - expected as f64 / 24.0).abs() < 0.001,
                    "frame {i} at {pts}"
                );
            }
            let args = crate::export::ffmpeg_audio_extract_args(
                source.to_str().unwrap(),
                audio.to_str().unwrap(),
                trim,
            );
            assert!(crate::proc::command("ffmpeg")
                .args(args)
                .output()
                .unwrap()
                .status
                .success());
            let length = crate::proc::command("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "format=duration",
                    "-of",
                    "csv=p=0",
                ])
                .arg(audio)
                .output()
                .unwrap();
            assert!(
                (String::from_utf8(length.stdout)
                    .unwrap()
                    .trim()
                    .parse::<f64>()
                    .unwrap()
                    - 1.0)
                    .abs()
                    < 0.03
            );
            assert_eq!(local.original("local:test").unwrap(), input);
            std::fs::write(&input, "changed").unwrap();
            assert!(local.original("local:test").is_err());
        }
    }
}
