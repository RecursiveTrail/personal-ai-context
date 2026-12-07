//! portable-pty sessions for TermView fallback (and inject when Ghostty owns shell).

use parking_lot::Mutex;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

pub struct PtySession {
    pub id: String,
    pub title: String,
    pub cwd: PathBuf,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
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

    pub fn create(&self, cwd: &Path) -> Result<String, String> {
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
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        let killer = child.clone_killer();
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let id = Uuid::new_v4().to_string();
        let index = {
            let mut n = self.next_index.lock();
            let i = *n;
            *n += 1;
            i
        };
        let title = format!("Terminal {index}");
        {
            let mut map = self.inner.lock();
            map.insert(
                id.clone(),
                PtySession {
                    id: id.clone(),
                    title: title.clone(),
                    cwd: cwd.to_path_buf(),
                    writer: Arc::new(Mutex::new(writer)),
                    _master: pair.master,
                    killer,
                },
            );
        }
        // Drain reader on a background thread (TermView / UI can poll later).
        let drain_id = id.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            let _ = drain_id;
        });
        Ok(id)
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
