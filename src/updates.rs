//! Scheduling is independent of the GPUI frame rate. The kit owns download,
//! checksum verification, replacement and restart.
use crate::settings::CommonSettings;
use anvil_update::{Config, State, Updater};
use std::time::{Duration, Instant};

const DAY: Duration = Duration::from_secs(86400);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Policy {
    Auto,
    Notify,
    Manual,
}
impl CommonSettings {
    pub fn policy(&self) -> Policy {
        if !self.check_updates {
            Policy::Manual
        } else if self.auto_install {
            Policy::Auto
        } else {
            Policy::Notify
        }
    }
    pub fn set_policy(&mut self, p: Policy) {
        self.check_updates = p != Policy::Manual;
        self.auto_install = p == Policy::Auto;
    }
}

#[derive(Default)]
struct Schedule {
    next: Option<Instant>,
    /// Only the result of a stable-only background request may install silently.
    automatic: bool,
}
impl Schedule {
    fn due(&self, s: &CommonSettings, now: Instant) -> bool {
        s.check_updates && self.next.is_none_or(|time| now >= time)
    }
    fn started(&mut self, s: &CommonSettings, manual: bool, now: Instant) {
        self.next = Some(now + DAY);
        self.automatic = !manual && s.policy() == Policy::Auto && !s.prerelease;
    }
    fn take_install(&mut self, s: &CommonSettings, version: &anvil_update::Version) -> bool {
        std::mem::take(&mut self.automatic)
            && s.policy() == Policy::Auto
            && !s.prerelease
            && !version.is_prerelease()
            && s.skip_version.as_deref() != Some(version.to_string().as_str())
    }
}

pub struct Updates {
    pub client: Updater,
    schedule: Schedule,
}
impl Updates {
    pub fn new() -> Self {
        Self {
            client: Updater::with_repaint(
                Config::new("tetrachrome", env!("CARGO_PKG_VERSION"), "AgitAngst/Tetrachrome"),
                || {},
            ),
            schedule: Schedule::default(),
        }
    }
    pub fn changed(&mut self) {
        self.schedule = Schedule::default();
        if matches!(self.client.state(), State::Available(_) | State::Failed { .. }) {
            self.client.dismiss()
        }
    }
    pub fn check(&mut self, s: &CommonSettings, manual: bool) {
        if matches!(self.client.state(), State::Checking | State::Downloading { .. } | State::Ready { .. }) {
            return;
        }
        self.schedule.started(s, manual, Instant::now());
        self.client.check(s.prerelease, s.skip_version.as_deref(), manual);
    }
    pub fn tick(&mut self, s: &CommonSettings) -> State {
        let state = self.client.state();
        if matches!(state, State::Checking | State::Downloading { .. } | State::Ready { .. }) {
            return state;
        }
        if self.schedule.due(s, Instant::now()) {
            self.check(s, false);
            // Arrange another frame even if the background thread returns immediately.
            return State::Checking;
        }
        if let State::Available(ref update) = state
            && self.schedule.take_install(s, &update.version)
            && !self.client.dismissed()
        {
            self.client.install();
            return self.client.state();
        }
        state
    }
    pub fn next(&self, s: &CommonSettings) -> Option<Instant> {
        self.schedule.next.filter(|_| s.check_updates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_update::Version;
    #[test]
    fn old_opt_out_survives_and_modes_round_trip() {
        let mut s: CommonSettings = serde_json::from_str(r#"{"check_updates":false}"#).unwrap();
        assert_eq!(s.policy(), Policy::Manual);
        assert!(!Schedule::default().due(&s, Instant::now()));
        for p in [Policy::Auto, Policy::Notify, Policy::Manual] {
            s.set_policy(p);
            let copy: CommonSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            assert_eq!(copy.policy(), p)
        }
    }
    #[test]
    fn checks_daily_and_consumes_only_one_install() {
        let s = CommonSettings::default();
        let now = Instant::now();
        let mut q = Schedule::default();
        assert!(q.due(&s, now));
        q.started(&s, false, now);
        assert!(!q.due(&s, now + DAY - Duration::from_secs(1)));
        assert!(q.due(&s, now + DAY));
        let v = Version::parse("v1.2.3").unwrap();
        assert!(q.take_install(&s, &v));
        assert!(!q.take_install(&s, &v));
    }
    #[test]
    fn manual_preview_skipped_or_changed_policy_cannot_install() {
        let mut s = CommonSettings::default();
        let mut q = Schedule::default();
        let v = Version::parse("v1.2.3").unwrap();
        q.started(&s, true, Instant::now());
        assert!(!q.take_install(&s, &v));
        q.started(&s, false, Instant::now());
        assert!(!q.take_install(&s, &Version::parse("1.2.4-beta.1").unwrap()));
        s.prerelease = true;
        q.started(&s, false, Instant::now());
        assert!(!q.take_install(&s, &v));
        s.prerelease = false;
        q.started(&s, false, Instant::now());
        s.skip_version = Some("1.2.3".into());
        assert!(!q.take_install(&s, &v));
        s.skip_version = None;
        q.started(&s, false, Instant::now());
        s.set_policy(Policy::Notify);
        assert!(!q.take_install(&s, &v));
    }
}
