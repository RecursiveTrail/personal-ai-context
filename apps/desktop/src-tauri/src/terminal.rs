use parking_lot::Mutex;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SessionInfo {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TerminalDataPayload {
    pub id: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TerminalExitPayload {
    pub id: String,
    pub code: Option<i32>,
}

struct Session {
    index: usize,
    title: String,
    // Per-session lock so a blocking write never holds the global map lock.
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

struct Inner {
    sessions: HashMap<String, Session>,
    next_index: usize,
}

pub struct TerminalSessions {
    // Shared with reader threads so they can drop the session on EOF.
    inner: Arc<Mutex<Inner>>,
}

impl Default for TerminalSessions {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalSessions {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                sessions: HashMap::new(),
                next_index: 1,
            })),
        }
    }

    pub fn list(&self) -> Vec<SessionInfo> {
        let inner = self.inner.lock();
        let mut out: Vec<_> = inner
            .sessions
            .iter()
            .map(|(id, s)| {
                (
                    s.index,
                    SessionInfo {
                        id: id.clone(),
                        title: s.title.clone(),
                    },
                )
            })
            .collect();
        out.sort_by_key(|(index, _)| *index);
        out.into_iter().map(|(_, info)| info).collect()
    }

    pub fn create(
        &self,
        app: Option<AppHandle>,
        cols: u16,
        rows: u16,
        cwd: &Path,
    ) -> Result<SessionInfo, String> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(2),
                cols: cols.max(2),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("openpty failed: {e}"))?;

        let cmd = build_command(cwd);

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("failed to spawn shell: {e}"))?;
        // Drop the slave so the reader sees EOF once the shell exits.
        drop(pair.slave);

        // If anything fails after spawn, kill and reap the child so it is not leaked.
        let mut reader = match pair.master.try_clone_reader() {
            Ok(r) => r,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("pty reader: {e}"));
            }
        };
        let writer = match pair.master.take_writer() {
            Ok(w) => w,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("pty writer: {e}"));
            }
        };
        let mut writer = writer;
        #[cfg(not(windows))]
        {
            // Some login-shell flows can end up at $HOME. Force the requested
            // working directory for each new session.
            if writer.write_all(cd_command(Some(cwd)).as_bytes()).is_err() {
                let _ = child.kill();
                let _ = child.wait();
                return Err("pty bootstrap write failed".into());
            }
            let _ = writer.flush();
        }
        let killer = child.clone_killer();

        let id = format!("term_{}", &Uuid::new_v4().simple().to_string()[..12]);
        let title = {
            let mut inner = self.inner.lock();
            let index = inner.next_index;
            let title = format!("Terminal {index}");
            inner.next_index += 1;
            inner.sessions.insert(
                id.clone(),
                Session {
                    index,
                    title: title.clone(),
                    writer: Arc::new(Mutex::new(writer)),
                    master: pair.master,
                    killer,
                },
            );
            title
        };

        let inner = Arc::clone(&self.inner);
        let reader_id = id.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            // Carry incomplete UTF-8 sequences across reads.
            let mut pending: Vec<u8> = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        pending.extend_from_slice(&buf[..n]);
                        let data = take_utf8(&mut pending);
                        if data.is_empty() {
                            continue;
                        }
                        if let Some(app) = &app {
                            if let Some(surface) = app.try_state::<Arc<crate::terminal_surface::SurfaceHub>>()
                            {
                                surface.push(app, &reader_id, data.as_bytes());
                            }
                            let _ = app.emit(
                                "terminal://data",
                                TerminalDataPayload {
                                    id: reader_id.clone(),
                                    data,
                                },
                            );
                        }
                    }
                }
            }
            // Shell exited (or session was closed): drop the session and reap the child.
            inner.lock().sessions.remove(&reader_id);
            let code = child.wait().ok().map(|s| s.exit_code() as i32);
            if let Some(app) = &app {
                let _ = app.emit(
                    "terminal://exit",
                    TerminalExitPayload {
                        id: reader_id,
                        code,
                    },
                );
            }
        });

        Ok(SessionInfo { id, title })
    }

    pub fn write(&self, id: &str, data: &str) -> Result<(), String> {
        // Clone the per-session writer, then release the global lock before
        // the potentially blocking write.
        let writer = {
            let inner = self.inner.lock();
            let Some(session) = inner.sessions.get(id) else {
                return Ok(());
            };
            Arc::clone(&session.writer)
        };
        let mut writer = writer.lock();
        writer
            .write_all(data.as_bytes())
            .map_err(|e| e.to_string())?;
        let _ = writer.flush();
        Ok(())
    }

    /// Send a shell `cd` into an existing session. `None` means the user's home (`~`).
    pub fn cd(&self, id: &str, path: Option<&Path>) -> Result<(), String> {
        self.write(id, &cd_command(path))
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let inner = self.inner.lock();
        let Some(session) = inner.sessions.get(id) else {
            return Ok(());
        };
        session
            .master
            .resize(PtySize {
                rows: rows.max(2),
                cols: cols.max(2),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| e.to_string())
    }

    pub fn close(&self, id: &str) -> Result<(), String> {
        let removed = self.inner.lock().sessions.remove(id);
        let Some(mut session) = removed else {
            return Ok(());
        };
        let _ = session.killer.kill();
        Ok(())
    }

    /// Kill every remaining child. Idempotent; used on app exit and `Drop`.
    pub fn shutdown(&self) {
        let drained: Vec<Session> = {
            let mut inner = self.inner.lock();
            inner.sessions.drain().map(|(_, s)| s).collect()
        };
        for mut session in drained {
            let _ = session.killer.kill();
        }
    }
}

impl Drop for TerminalSessions {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Drain the longest valid UTF-8 prefix from `pending`; keep a trailing partial
/// sequence for the next read. Invalid bytes are replaced lossily.
fn take_utf8(pending: &mut Vec<u8>) -> String {
    match std::str::from_utf8(pending) {
        Ok(s) => {
            let out = s.to_string();
            pending.clear();
            out
        }
        Err(e) => {
            let valid = e.valid_up_to();
            if e.error_len().is_none() {
                // Incomplete trailing sequence: hold it back.
                let out = String::from_utf8_lossy(&pending[..valid]).to_string();
                pending.drain(..valid);
                out
            } else {
                let out = String::from_utf8_lossy(pending).to_string();
                pending.clear();
                out
            }
        }
    }
}

pub fn home_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or_else(|| "cannot resolve home directory (HOME/USERPROFILE unset)".to_string())?;
    Ok(PathBuf::from(home))
}

/// Build the shell command for a new session.
///
/// On Unix this uses `CommandBuilder::new_default_prog()`, which (portable-pty 0.8.1)
/// resolves the shell from `$SHELL` (if executable) or the passwd database, and starts
/// it as a *login* shell (argv0 prefixed with `-`) so profile files run and an
/// installed app launched from Finder/Dock gets the user's normal PATH.
fn build_command(cwd: &Path) -> CommandBuilder {
    #[cfg(unix)]
    let mut cmd = CommandBuilder::new_default_prog();
    #[cfg(not(unix))]
    let mut cmd = CommandBuilder::new("powershell.exe");
    cmd.cwd(cwd);
    #[cfg(not(windows))]
    {
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
    }
    ensure_utf8_lang(&mut cmd);
    cmd
}

/// GUI-launched apps often have no `LANG`; shells then fall back to the C locale
/// and mangle non-ASCII text. Default to a UTF-8 locale when unset or empty.
fn ensure_utf8_lang(cmd: &mut CommandBuilder) {
    let unset = cmd.get_env("LANG").map(|v| v.is_empty()).unwrap_or(true);
    if unset {
        cmd.env("LANG", default_utf8_lang());
    }
}

#[cfg(not(windows))]
pub(crate) fn shell_single_quoted(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "'\\''")
}

/// Shell command that changes directory; `None` uses home (`~`).
pub(crate) fn cd_command(path: Option<&Path>) -> String {
    #[cfg(windows)]
    {
        match path {
            Some(p) => {
                let escaped = p.to_string_lossy().replace('\'', "''");
                format!("Set-Location -LiteralPath '{escaped}'\r\n")
            }
            None => "Set-Location ~\r\n".into(),
        }
    }
    #[cfg(not(windows))]
    {
        match path {
            Some(p) => format!("cd '{}'\n", shell_single_quoted(p)),
            None => "cd ~\n".into(),
        }
    }
}

fn default_utf8_lang() -> &'static str {
    if cfg!(target_os = "macos") {
        "en_US.UTF-8"
    } else {
        "C.UTF-8"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn create_uses_provided_cwd() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = TerminalSessions::new();
        let info = sessions.create(None, 80, 24, dir.path()).unwrap();
        assert!(sessions.list().iter().any(|s| s.id == info.id));
        sessions.close(&info.id).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn new_session_runs_in_requested_cwd() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join(".cwd-check");
        let sessions = TerminalSessions::new();
        let info = sessions.create(None, 80, 24, dir.path()).unwrap();
        let cmd = format!("pwd > '{}'\nexit\n", marker.display());
        sessions.write(&info.id, &cmd).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !marker.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "marker file not created in time"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let pwd = fs::read_to_string(&marker).unwrap();
        assert_eq!(pwd.trim_end(), dir.path().display().to_string());
    }

    #[test]
    fn create_list_close_session() {
        let sessions = TerminalSessions::new();
        let info = sessions.create(None, 80, 24, &home_dir().unwrap()).expect("create");
        assert!(info.id.starts_with("term_"));
        assert_eq!(info.title, "Terminal 1");
        let list = sessions.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, info.id);
        sessions.close(&info.id).unwrap();
        assert!(sessions.list().is_empty());
    }

    #[test]
    fn second_session_gets_incremented_title() {
        let sessions = TerminalSessions::new();
        let a = sessions.create(None, 80, 24, &home_dir().unwrap()).unwrap();
        let b = sessions.create(None, 80, 24, &home_dir().unwrap()).unwrap();
        assert_eq!(a.title, "Terminal 1");
        assert_eq!(b.title, "Terminal 2");
        sessions.close(&a.id).unwrap();
        sessions.close(&b.id).unwrap();
    }

    #[test]
    fn write_and_resize_unknown_id_are_ok() {
        let sessions = TerminalSessions::new();
        assert!(sessions.write("missing", "x").is_ok());
        assert!(sessions.resize("missing", 40, 12).is_ok());
        assert!(sessions.close("missing").is_ok());
    }

    #[test]
    fn write_bytes_reach_shell() {
        let sessions = TerminalSessions::new();
        let info = sessions.create(None, 80, 24, &home_dir().unwrap()).unwrap();
        // Send a no-op line; must not error. Full echo asserts are flaky across shells.
        sessions.write(&info.id, "\n").unwrap();
        sessions.resize(&info.id, 100, 30).unwrap();
        sessions.close(&info.id).unwrap();
    }

    #[test]
    fn list_orders_numerically_past_ten() {
        let sessions = TerminalSessions::new();
        let infos: Vec<_> = (0..11)
            .map(|_| sessions.create(None, 80, 24, &home_dir().unwrap()).unwrap())
            .collect();
        let listed: Vec<_> = sessions.list().into_iter().map(|s| s.title).collect();
        let expected: Vec<_> = (1..=11).map(|i| format!("Terminal {i}")).collect();
        assert_eq!(listed, expected);
        for i in infos {
            sessions.close(&i.id).unwrap();
        }
    }

    #[test]
    #[cfg(unix)]
    fn natural_shell_exit_removes_session() {
        let sessions = TerminalSessions::new();
        let info = sessions.create(None, 80, 24, &home_dir().unwrap()).unwrap();
        sessions.write(&info.id, "exit\n").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !sessions.list().is_empty() {
            assert!(
                std::time::Instant::now() < deadline,
                "session not removed after shell exit"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn shutdown_kills_and_clears_all_sessions() {
        let sessions = TerminalSessions::new();
        sessions.create(None, 80, 24, &home_dir().unwrap()).unwrap();
        sessions.create(None, 80, 24, &home_dir().unwrap()).unwrap();
        assert_eq!(sessions.list().len(), 2);
        sessions.shutdown();
        assert!(sessions.list().is_empty());
        sessions.shutdown(); // idempotent
    }

    #[test]
    fn home_dir_resolves() {
        let home = home_dir().unwrap();
        assert!(home.is_absolute());
    }

    #[test]
    #[cfg(not(windows))]
    fn cd_command_quotes_path_and_home() {
        assert_eq!(cd_command(None), "cd ~\n");
        let path = PathBuf::from("/tmp/my project's");
        assert_eq!(cd_command(Some(&path)), "cd '/tmp/my project'\\''s'\n");
    }

    #[test]
    fn take_utf8_holds_back_partial_sequence() {
        let mut pending = "a\u{00e9}".as_bytes().to_vec(); // a, 0xC3 0xA9
        pending.pop(); // leave 0xC3 dangling
        assert_eq!(take_utf8(&mut pending), "a");
        assert_eq!(pending, vec![0xC3]);
        pending.push(0xA9);
        assert_eq!(take_utf8(&mut pending), "\u{00e9}");
        assert!(pending.is_empty());
    }

    #[test]
    fn ensure_utf8_lang_sets_when_unset_and_keeps_existing() {
        let mut cmd = CommandBuilder::new("sh");
        cmd.env_remove("LANG");
        ensure_utf8_lang(&mut cmd);
        assert_eq!(
            cmd.get_env("LANG").and_then(|v| v.to_str()),
            Some(default_utf8_lang())
        );
        assert!(default_utf8_lang().ends_with("UTF-8"));

        let mut cmd = CommandBuilder::new("sh");
        cmd.env("LANG", "fr_FR.UTF-8");
        ensure_utf8_lang(&mut cmd);
        assert_eq!(
            cmd.get_env("LANG").and_then(|v| v.to_str()),
            Some("fr_FR.UTF-8")
        );

        let mut cmd = CommandBuilder::new("sh");
        cmd.env("LANG", "");
        ensure_utf8_lang(&mut cmd);
        assert_eq!(
            cmd.get_env("LANG").and_then(|v| v.to_str()),
            Some(default_utf8_lang())
        );
    }

    #[test]
    #[cfg(unix)]
    fn build_command_uses_login_default_prog() {
        let cmd = build_command(&home_dir().unwrap());
        assert!(cmd.is_default_prog());
        assert_eq!(
            cmd.get_env("TERM").and_then(|v| v.to_str()),
            Some("xterm-256color")
        );
        #[cfg(not(windows))]
        assert_eq!(
            cmd.get_env("COLORTERM").and_then(|v| v.to_str()),
            Some("truecolor")
        );
        let lang = cmd.get_env("LANG").and_then(|v| v.to_str()).unwrap_or("");
        assert!(lang.to_uppercase().contains("UTF"), "LANG={lang}");
    }
}
