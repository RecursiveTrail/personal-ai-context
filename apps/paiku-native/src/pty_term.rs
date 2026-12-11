//! portable-pty sessions owned by Paiku (`PtyHub`).
//!
//! Track B: TermView polls [`PtyHub::take_output`] and feeds bytes into
//! libghostty-vt (`vt_write`); keys/paste call [`PtyHub::write`] /
//! [`PtyHub::inject_text`]. Resize uses [`PtyHub::resize`] (winsize).
//! Keep this hub as the sole shell I/O owner (FR2).

use parking_lot::Mutex;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct PtySession {
    pub id: String,
    pub title: String,
    pub cwd: PathBuf,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    output: Arc<Mutex<Vec<u8>>>,
    created_at: Instant,
    /// Millis since `created_at` of the last shell output (0 = none yet).
    last_output_ms: Arc<AtomicU64>,
    _master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

pub struct PtyHub {
    inner: Mutex<HashMap<String, PtySession>>,
    next_index: Mutex<usize>,
}

impl PtyHub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(HashMap::new()),
            next_index: Mutex::new(1),
        })
    }

    pub fn has(&self, id: &str) -> bool {
        self.inner.lock().contains_key(id)
    }

    /// Create (or no-op if already present) a PTY keyed by the Terminal tab id.
    pub fn create(&self, id: &str, cwd: &Path) -> Result<(), String> {
        if self.inner.lock().contains_key(id) {
            return Ok(());
        }
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 24,
                cols: 80,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| e.to_string())?;
        let mut cmd = CommandBuilder::new_default_prog();
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        // Propagate tab id so agent hooks can associate sessions (FR2).
        cmd.env("PAIKU_TAB_ID", id);
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        let killer = child.clone_killer();
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let index = {
            let mut n = self.next_index.lock();
            let i = *n;
            *n += 1;
            i
        };
        let title = format!("Terminal {index}");
        let output = Arc::new(Mutex::new(Vec::new()));
        let output_bg = output.clone();
        let created_at = Instant::now();
        let last_output_ms = Arc::new(AtomicU64::new(0));
        let last_output_bg = last_output_ms.clone();
        {
            let mut map = self.inner.lock();
            map.insert(
                id.to_string(),
                PtySession {
                    id: id.to_string(),
                    title: title.clone(),
                    cwd: cwd.to_path_buf(),
                    writer: Arc::new(Mutex::new(writer)),
                    output,
                    created_at,
                    last_output_ms,
                    _master: pair.master,
                    killer,
                },
            );
        }
        // QA: `PAIKU_DEV_PTY_TRACE=<dir>` appends raw PTY output to `<dir>/<tab-id>.raw`.
        let mut trace = std::env::var_os("PAIKU_DEV_PTY_TRACE").and_then(|dir| {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).ok()?;
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(format!("{id}.raw")))
                .ok()
        });
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Some(f) = trace.as_mut() {
                            let _ = f.write_all(&buf[..n]);
                        }
                        output_bg.lock().extend_from_slice(&buf[..n]);
                        let ms = (created_at.elapsed().as_millis() as u64).max(1);
                        last_output_bg.store(ms, Ordering::Relaxed);
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(())
    }

    pub fn take_output(&self, id: &str) -> Vec<u8> {
        let map = self.inner.lock();
        let Some(session) = map.get(id) else {
            return Vec::new();
        };
        let mut out = session.output.lock();
        if out.is_empty() {
            return Vec::new();
        }
        std::mem::take(&mut *out)
    }

    pub fn write(&self, id: &str, data: &[u8]) -> Result<(), String> {
        let writer = {
            let map = self.inner.lock();
            let session = map.get(id).ok_or_else(|| format!("unknown session {id}"))?;
            session.writer.clone()
        };
        {
            let mut w = writer.lock();
            w.write_all(data).map_err(|e| e.to_string())?;
            w.flush().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Shell readiness for one-shot injects: the shell has printed output (prompt) and has
    /// been quiet for `quiet`. `None` when no PTY exists for `id`.
    pub fn shell_ready(&self, id: &str, quiet: Duration) -> Option<bool> {
        let map = self.inner.lock();
        let session = map.get(id)?;
        let last = session.last_output_ms.load(Ordering::Relaxed);
        if last == 0 {
            return Some(false);
        }
        let now = session.created_at.elapsed().as_millis() as u64;
        Some(now.saturating_sub(last) >= quiet.as_millis() as u64)
    }

    /// Age of the PTY for `id` (for inject fallbacks when a shell prints nothing).
    pub fn age(&self, id: &str) -> Option<Duration> {
        self.inner.lock().get(id).map(|s| s.created_at.elapsed())
    }

    pub fn inject_text(&self, id: &str, text: &str) -> Result<(), String> {
        self.write(id, text.as_bytes())
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let map = self.inner.lock();
        let session = map.get(id).ok_or_else(|| format!("unknown session {id}"))?;
        session
            ._master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| e.to_string())
    }

    pub fn close(&self, id: &str) {
        if let Some(mut session) = self.inner.lock().remove(id) {
            let _ = session.killer.kill();
        }
    }

    pub fn title(&self, id: &str) -> Option<String> {
        self.inner.lock().get(id).map(|s| s.title.clone())
    }

    pub fn set_cwd(&self, id: &str, cwd: PathBuf) {
        if let Some(s) = self.inner.lock().get_mut(id) {
            s.cwd = cwd;
        }
    }
}
