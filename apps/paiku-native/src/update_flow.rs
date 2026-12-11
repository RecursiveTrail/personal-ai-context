//! Pure (AppKit-free) state machine for **Paiku → Check for Updates…**.
//!
//! Guarantees (2026-12-11 single-dialog requirements):
//! - one check/download in flight at a time (repeat clicks are no-ops),
//! - no modal while the network check or download runs,
//! - each check ends in exactly one result dialog.

use crate::updater::UpdateCheckResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePhase {
    Idle,
    /// Network check running (no modal; menu disabled + status hint).
    Checking,
    /// "Update available" prompt is on screen.
    Prompting,
    /// DMG download running (no modal; menu disabled + status hint).
    Downloading,
    /// Download finished; install helper is about to take over (app exits).
    Installing,
}

/// What the single result dialog of a finished check should say / offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    UpToDate { current: String, latest: String },
    /// Newer release with a matching DMG → Download & Install / Later prompt.
    Available { tag: String, dmg_url: String, page: String },
    /// Newer release without a DMG for this arch → one alert + open release page.
    NoDmg { tag: String, page: String },
    Failed { err: String },
}

impl CheckOutcome {
    pub fn from_result(result: Result<UpdateCheckResult, String>, current: &str) -> Self {
        match result {
            Err(err) => CheckOutcome::Failed { err },
            Ok(r) if !r.newer => CheckOutcome::UpToDate {
                current: current.to_string(),
                latest: r.tag,
            },
            Ok(r) => match r.dmg_url {
                Some(url) => CheckOutcome::Available {
                    tag: r.tag,
                    dmg_url: url,
                    page: r.html_url,
                },
                None => CheckOutcome::NoDmg {
                    tag: r.tag,
                    page: r.html_url,
                },
            },
        }
    }

    /// Alert body text (title is always "Updates"). `Available` uses the prompt text.
    pub fn message(&self) -> String {
        match self {
            CheckOutcome::UpToDate { current, latest } => {
                format!("Paiku {current} is up to date.\n(Latest release: {latest})")
            }
            CheckOutcome::Available { tag, .. } => format!(
                "Paiku {tag} is available.\nDownload and install it now? Paiku will restart to install."
            ),
            CheckOutcome::NoDmg { tag, .. } => format!(
                "Update {tag} available (no matching DMG for this arch).\nOpened release page."
            ),
            CheckOutcome::Failed { err } => format!("Check failed: {err}"),
        }
    }
}

#[derive(Debug)]
pub struct UpdateFlow {
    phase: UpdatePhase,
}

impl Default for UpdateFlow {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdateFlow {
    pub fn new() -> Self {
        Self {
            phase: UpdatePhase::Idle,
        }
    }

    #[cfg(test)]
    pub fn phase(&self) -> UpdatePhase {
        self.phase
    }

    /// True while the menu item must be disabled (anything but Idle).
    pub fn in_flight(&self) -> bool {
        self.phase != UpdatePhase::Idle
    }

    /// Menu title for the current phase.
    pub fn menu_title(&self) -> &'static str {
        match self.phase {
            UpdatePhase::Checking => "Checking for Updates…",
            UpdatePhase::Downloading | UpdatePhase::Installing => "Downloading Update…",
            UpdatePhase::Idle | UpdatePhase::Prompting => "Check for Updates…",
        }
    }

    /// Start a check. Returns `false` (no-op) when something is already in flight.
    pub fn begin_check(&mut self) -> bool {
        if self.phase != UpdatePhase::Idle {
            return false;
        }
        self.phase = UpdatePhase::Checking;
        true
    }

    /// Check finished. Returns `true` when the outcome is a prompt (phase → Prompting);
    /// otherwise the flow returns to Idle and the caller shows one result alert.
    pub fn on_check_finished(&mut self, outcome: &CheckOutcome) -> bool {
        if self.phase != UpdatePhase::Checking {
            return false;
        }
        if matches!(outcome, CheckOutcome::Available { .. }) {
            self.phase = UpdatePhase::Prompting;
            true
        } else {
            self.phase = UpdatePhase::Idle;
            false
        }
    }

    /// Prompt answered. Returns `true` when the caller should start the download.
    pub fn on_prompt_answer(&mut self, install: bool) -> bool {
        if self.phase != UpdatePhase::Prompting {
            return false;
        }
        if install {
            self.phase = UpdatePhase::Downloading;
            true
        } else {
            self.phase = UpdatePhase::Idle;
            false
        }
    }

    /// Download finished. Ok → Installing (app is about to exit); Err → Idle.
    pub fn on_download_finished(&mut self, ok: bool) {
        if self.phase != UpdatePhase::Downloading {
            return;
        }
        self.phase = if ok {
            UpdatePhase::Installing
        } else {
            UpdatePhase::Idle
        };
    }

    /// Install handoff failed (helper could not spawn) → allow another check.
    pub fn on_install_failed(&mut self) {
        if self.phase == UpdatePhase::Installing {
            self.phase = UpdatePhase::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn res(newer: bool, dmg: Option<&str>) -> UpdateCheckResult {
        UpdateCheckResult {
            tag: "v9.9.9".into(),
            html_url: "https://github.com/x/releases/tag/v9.9.9".into(),
            notes: String::new(),
            newer,
            dmg_name: dmg.map(|_| "Paiku_native_aarch64.dmg".into()),
            dmg_url: dmg.map(String::from),
        }
    }

    #[test]
    fn outcome_classifies_all_results() {
        assert!(matches!(
            CheckOutcome::from_result(Ok(res(false, None)), "0.4.21"),
            CheckOutcome::UpToDate { .. }
        ));
        assert!(matches!(
            CheckOutcome::from_result(Ok(res(true, Some("https://github.com/a.dmg"))), "0.4.21"),
            CheckOutcome::Available { .. }
        ));
        assert!(matches!(
            CheckOutcome::from_result(Ok(res(true, None)), "0.4.21"),
            CheckOutcome::NoDmg { .. }
        ));
        assert!(matches!(
            CheckOutcome::from_result(Err("offline".into()), "0.4.21"),
            CheckOutcome::Failed { .. }
        ));
    }

    #[test]
    fn up_to_date_message_matches_spec() {
        let o = CheckOutcome::from_result(Ok(res(false, None)), "0.4.21");
        assert_eq!(o.message(), "Paiku 0.4.21 is up to date.\n(Latest release: v9.9.9)");
    }

    #[test]
    fn second_check_is_noop_while_in_flight() {
        let mut f = UpdateFlow::new();
        assert!(f.begin_check());
        assert!(f.in_flight());
        assert_eq!(f.menu_title(), "Checking for Updates…");
        assert!(!f.begin_check(), "repeat click must not start a parallel check");
        assert_eq!(f.phase(), UpdatePhase::Checking);
    }

    #[test]
    fn up_to_date_and_failure_return_to_idle() {
        for outcome in [
            CheckOutcome::from_result(Ok(res(false, None)), "1"),
            CheckOutcome::from_result(Err("x".into()), "1"),
            CheckOutcome::from_result(Ok(res(true, None)), "1"),
        ] {
            let mut f = UpdateFlow::new();
            f.begin_check();
            assert!(!f.on_check_finished(&outcome));
            assert_eq!(f.phase(), UpdatePhase::Idle);
            assert!(!f.in_flight());
            assert_eq!(f.menu_title(), "Check for Updates…");
        }
    }

    #[test]
    fn later_ends_flow_without_download() {
        let mut f = UpdateFlow::new();
        f.begin_check();
        let o = CheckOutcome::from_result(Ok(res(true, Some("https://github.com/a.dmg"))), "1");
        assert!(f.on_check_finished(&o));
        assert_eq!(f.phase(), UpdatePhase::Prompting);
        assert!(f.in_flight(), "no second check while the prompt is up");
        assert!(!f.on_prompt_answer(false));
        assert_eq!(f.phase(), UpdatePhase::Idle);
    }

    #[test]
    fn install_downloads_then_installs_or_recovers() {
        let mut f = UpdateFlow::new();
        f.begin_check();
        let o = CheckOutcome::from_result(Ok(res(true, Some("https://github.com/a.dmg"))), "1");
        f.on_check_finished(&o);
        assert!(f.on_prompt_answer(true));
        assert_eq!(f.phase(), UpdatePhase::Downloading);
        assert!(!f.begin_check());
        f.on_download_finished(false);
        assert_eq!(f.phase(), UpdatePhase::Idle);

        let mut f = UpdateFlow::new();
        f.begin_check();
        f.on_check_finished(&o);
        f.on_prompt_answer(true);
        f.on_download_finished(true);
        assert_eq!(f.phase(), UpdatePhase::Installing);
        f.on_install_failed();
        assert_eq!(f.phase(), UpdatePhase::Idle);
    }

    #[test]
    fn stray_events_do_not_change_phase() {
        let mut f = UpdateFlow::new();
        assert!(!f.on_check_finished(&CheckOutcome::Failed { err: "x".into() }));
        assert!(!f.on_prompt_answer(true));
        f.on_download_finished(true);
        assert_eq!(f.phase(), UpdatePhase::Idle);
    }
}
