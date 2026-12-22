//! One cancellable export at a time, including yt-dlp's ffmpeg children.
use std::io::Read;
use std::process::{Output, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::Duration;

#[derive(Default)]
pub struct Exports(Mutex<Option<Arc<AtomicBool>>>);

pub struct Job<'a> {
    owner: &'a Exports,
    cancelled: Arc<AtomicBool>,
}

impl Exports {
    pub fn begin(&self) -> Result<Job<'_>, String> {
        let mut active = self.0.lock().unwrap();
        if active.is_some() {
            return Err("An export is already running".into());
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        *active = Some(cancelled.clone());
        Ok(Job {
            owner: self,
            cancelled,
        })
    }

    fn cancel(&self) {
        if let Some(flag) = self.0.lock().unwrap().as_ref() {
            flag.store(true, Ordering::Release);
        }
    }
}

#[tauri::command]
pub fn cancel_export(exports: tauri::State<'_, Exports>) {
    exports.cancel();
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        *self.owner.0.lock().unwrap() = None;
    }
}

impl Job<'_> {
    pub async fn run(&self, tool: &'static str, args: Vec<String>) -> Result<Output, String> {
        let cancelled = self.cancelled.clone();
        tauri::async_runtime::spawn_blocking(move || run(tool, args, &cancelled))
            .await
            .map_err(|e| e.to_string())?
    }
}

fn run(tool: &str, args: Vec<String>, cancelled: &AtomicBool) -> Result<Output, String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Export cancelled".into());
    }
    let mut command = crate::proc::command(tool);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to run {tool}: {e}"))?;
    let mut pipe = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        bytes
    });
    let status = loop {
        if cancelled.load(Ordering::Acquire) {
            let pid = child.id().to_string();
            #[cfg(unix)]
            let _ = crate::proc::command("/bin/kill")
                .args(["-KILL", "--", &format!("-{pid}")])
                .status();
            #[cfg(windows)]
            let _ = crate::proc::command("taskkill")
                .args(["/PID", &pid, "/T", "/F"])
                .status();
            let _ = child.kill();
            let _ = child.wait();
            return Err("Export cancelled".into());
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    Ok(Output {
        status,
        stdout: vec![],
        stderr: reader.join().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_only_affects_current_export() {
        let exports = Exports::default();
        let job = exports.begin().unwrap();
        assert!(exports.begin().is_err());
        exports.cancel();
        assert_eq!(
            run("unused", vec![], &job.cancelled).unwrap_err(),
            "Export cancelled"
        );
        drop(job);
        assert!(!exports.begin().unwrap().cancelled.load(Ordering::Acquire));
    }

    #[cfg(unix)]
    #[test]
    fn stops_running_tool() {
        let flag = Arc::new(AtomicBool::new(false));
        let copy = flag.clone();
        let handle = std::thread::spawn(move || run("/bin/sleep", vec!["5".into()], &copy));
        std::thread::sleep(Duration::from_millis(200));
        flag.store(true, Ordering::Release);
        assert_eq!(handle.join().unwrap().unwrap_err(), "Export cancelled");
    }
}
