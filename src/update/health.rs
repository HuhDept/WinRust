//! Pure post-update shell health-check state machine (`[[test]]` target, std only).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HealthConfig {
    /// Polls allowed for a fresh (non-stale) shell process PID to first appear.
    pub startup_polls: usize,
    /// Consecutive polls the same fresh PID must stay alive to pass verification.
    pub stable_polls: usize,
    /// Maximum total polls before declaring instability.
    pub max_polls: usize,
    /// Number of distinct fresh PID exits that immediately trigger failure (catches crash loops).
    pub max_crashes: usize,
}

impl HealthConfig {
    /// Production timing: 500 ms per poll -> up to 8 s startup, 5 s continuous stability, 16 s total cap.
    pub(crate) const DEFAULT: Self = Self {
        startup_polls: 16,
        stable_polls: 10,
        max_polls: 32,
        max_crashes: 2,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HealthFailure {
    LaunchFailed,
    NeverStarted,
    CrashedEarly { exits: usize },
    Unstable,
}

impl HealthFailure {
    pub(crate) fn summary(self) -> String {
        match self {
            Self::LaunchFailed => "topbar task failed to start".into(),
            Self::NeverStarted => "topbar process did not appear after update".into(),
            Self::CrashedEarly { exits } => format!("topbar exited early after update ({exits}x)"),
            Self::Unstable => "topbar did not stay running continuously after update".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HealthVerdict {
    Healthy { pid: u32 },
    Failed(HealthFailure),
}

/// Minimum process age (5 s in 100 ns FILETIME units) before watch-time recovery marks a pending update verified.
pub(crate) const WATCH_MIN_AGE_100NS: u64 = 50_000_000;

/// Filters a process snapshot `(pid, lowercase_exe_path, created_100ns)` to fresh, non-stale instances of `target_lower`.
pub(crate) fn fresh_target_pids(
    procs: &[(u32, String, Option<u64>)],
    target_lower: &str,
    mtime_100ns: Option<u64>,
    is_stale: impl Fn(&str, &str, Option<u64>, Option<u64>) -> bool,
) -> Vec<u32> {
    procs
        .iter()
        .filter(|(_, p, created)| p == target_lower && !is_stale(p, target_lower, *created, mtime_100ns))
        .map(|(pid, _, _)| *pid)
        .collect()
}

/// Filters a process snapshot to fresh, non-stale instances that have been continuously alive for at least
/// `min_age_100ns` relative to `now_100ns` (used by zero-sleep watch-time recovery to reject crash-looping PIDs).
pub(crate) fn fresh_target_pids_aged(
    procs: &[(u32, String, Option<u64>)],
    target_lower: &str,
    mtime_100ns: Option<u64>,
    now_100ns: u64,
    min_age_100ns: u64,
    is_stale: impl Fn(&str, &str, Option<u64>, Option<u64>) -> bool,
) -> Vec<u32> {
    procs
        .iter()
        .filter(|(_, p, created)| {
            p == target_lower
                && !is_stale(p, target_lower, *created, mtime_100ns)
                && created.is_some_and(|c| c <= now_100ns && now_100ns.saturating_sub(c) >= min_age_100ns)
        })
        .map(|(pid, _, _)| *pid)
        .collect()
}

/// Watch-time / passive health verification requires no pending Stage 2 plugin refresh and at least one
/// aged fresh target PID so a pending backup is never marked Verified before Stage 2 updates `topbar.exe`.
pub(crate) fn can_mark_passive_verified(plugins_refresh_pending: bool, aged_fresh_pids: &[u32]) -> bool {
    !plugins_refresh_pending && !aged_fresh_pids.is_empty()
}

/// Observes a freshly restarted shell process across `cfg` polls.
/// Never short-circuits on `task_started == false`: if `rs-shell` already respawned a fresh `topbar.exe` during the
/// restart gap (causing Task Scheduler `IgnoreNew` to return `SCHED_E_ALREADY_RUNNING`), a stable fresh PID still
/// passes as `Healthy`. Requires a single non-stale PID to stay continuously alive for `cfg.stable_polls` checks.
pub(crate) fn evaluate_shell_health(
    task_started: bool,
    cfg: HealthConfig,
    mut poll_fresh_pids: impl FnMut() -> Vec<u32>,
    mut sleep_step: impl FnMut(),
) -> HealthVerdict {
    let stable_need = cfg.stable_polls.max(1);
    let max_polls = cfg.max_polls.max(stable_need);
    let crash_limit = cfg.max_crashes.max(1);
    let mut tracked_pid: Option<u32> = None;
    let mut stable_streak: usize = 0;
    let mut crashes: usize = 0;
    let mut saw_any = false;

    for step in 0..max_polls {
        let pids = poll_fresh_pids();
        if let Some(pid) = tracked_pid {
            if pids.contains(&pid) {
                stable_streak += 1;
                if stable_streak >= stable_need {
                    return HealthVerdict::Healthy { pid };
                }
            } else {
                crashes += 1;
                if crashes >= crash_limit {
                    return HealthVerdict::Failed(HealthFailure::CrashedEarly { exits: crashes });
                }
                tracked_pid = pids.first().copied();
                stable_streak = usize::from(tracked_pid.is_some());
                if stable_streak >= stable_need {
                    return HealthVerdict::Healthy { pid: tracked_pid.unwrap() };
                }
            }
        } else if let Some(&pid) = pids.first() {
            saw_any = true;
            tracked_pid = Some(pid);
            stable_streak = 1;
            if stable_streak >= stable_need {
                return HealthVerdict::Healthy { pid };
            }
        } else if !saw_any && step + 1 >= cfg.startup_polls.max(1) {
            return HealthVerdict::Failed(if task_started { HealthFailure::NeverStarted } else { HealthFailure::LaunchFailed });
        }
        if step + 1 < max_polls {
            sleep_step();
        }
    }
    if !saw_any {
        HealthVerdict::Failed(if task_started { HealthFailure::NeverStarted } else { HealthFailure::LaunchFailed })
    } else if crashes > 0 {
        HealthVerdict::Failed(HealthFailure::CrashedEarly { exits: crashes })
    } else {
        HealthVerdict::Failed(HealthFailure::Unstable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_CFG: HealthConfig = HealthConfig {
        startup_polls: 4,
        stable_polls: 3,
        max_polls: 10,
        max_crashes: 2,
    };

    #[test]
    fn task_launch_error_still_passes_when_rs_shell_respawned_healthy_topbar() {
        // Simulates rs-shell respawning topbar during the 250ms sleep before task::run("topbar") fails with IgnoreNew.
        let mut seq = [vec![777], vec![777], vec![777]].into_iter();
        let verdict = evaluate_shell_health(false, TEST_CFG, || seq.next().unwrap_or_default(), || {});
        assert_eq!(verdict, HealthVerdict::Healthy { pid: 777 });
    }

    #[test]
    fn task_launch_error_with_no_process_reports_launch_failed_after_startup_budget() {
        let mut polls = 0usize;
        let verdict = evaluate_shell_health(false, TEST_CFG, || { polls += 1; vec![] }, || {});
        assert_eq!(verdict, HealthVerdict::Failed(HealthFailure::LaunchFailed));
        assert_eq!(polls, TEST_CFG.startup_polls);
    }

    #[test]
    fn slow_startup_followed_by_continuous_same_pid_passes() {
        let mut seq = [vec![], vec![], vec![42], vec![42], vec![42]].into_iter();
        let mut sleeps = 0usize;
        let verdict = evaluate_shell_health(true, TEST_CFG, || seq.next().unwrap_or_default(), || sleeps += 1);
        assert_eq!(verdict, HealthVerdict::Healthy { pid: 42 });
        assert_eq!(sleeps, 4);
    }

    #[test]
    fn process_that_never_appears_fails_after_startup_budget() {
        let mut polls = 0usize;
        let verdict = evaluate_shell_health(true, TEST_CFG, || { polls += 1; vec![] }, || {});
        assert_eq!(verdict, HealthVerdict::Failed(HealthFailure::NeverStarted));
        assert_eq!(polls, TEST_CFG.startup_polls);
    }

    #[test]
    fn crash_loop_with_respawning_pids_fails_fast() {
        // rs-shell keeps respawning a broken topbar: PID 101 dies, PID 102 starts and dies -> fails at 2 exits.
        let mut seq = [vec![101], vec![102], vec![103]].into_iter();
        let verdict = evaluate_shell_health(true, TEST_CFG, || seq.next().unwrap_or_default(), || {});
        assert_eq!(verdict, HealthVerdict::Failed(HealthFailure::CrashedEarly { exits: 2 }));
    }

    #[test]
    fn single_transient_restart_that_stabilizes_passes_within_budget() {
        let mut seq = [vec![101], vec![202], vec![202], vec![202]].into_iter();
        let verdict = evaluate_shell_health(true, TEST_CFG, || seq.next().unwrap_or_default(), || {});
        assert_eq!(verdict, HealthVerdict::Healthy { pid: 202 });
    }

    #[test]
    fn fresh_target_pids_excludes_old_and_stale_processes() {
        let target = r"c:\program files\topbar\topbar.exe";
        let procs = vec![
            (10, format!("{target}.old"), Some(500)),
            (11, target.to_string(), Some(100)), // stale relative to mtime 20_000_000
            (12, target.to_string(), Some(25_000_000)),
            (13, r"c:\other\topbar.exe".to_string(), Some(25_000_000)),
        ];
        let fresh = fresh_target_pids(&procs, target, Some(20_000_000), |p, t, c, m| {
            p.starts_with(&format!("{t}.old")) || (p == t && c.zip(m).is_some_and(|(c, m)| c + 10_000_000 < m))
        });
        assert_eq!(fresh, vec![12]);
        const {
            assert!(HealthConfig::DEFAULT.max_polls >= HealthConfig::DEFAULT.startup_polls);
            assert!(HealthConfig::DEFAULT.max_polls >= HealthConfig::DEFAULT.stable_polls);
        }
        for f in [
            HealthFailure::LaunchFailed,
            HealthFailure::NeverStarted,
            HealthFailure::CrashedEarly { exits: 2 },
            HealthFailure::Unstable,
        ] {
            assert!(!f.summary().is_empty());
        }
    }

    #[test]
    fn fresh_target_pids_aged_requires_minimum_uptime() {
        let target = r"c:\program files\topbar\topbar.exe";
        let mtime = Some(100_000_000u64);
        let now = 200_000_000u64;
        let procs = vec![
            (1, target.to_string(), Some(now - 10_000_000)), // only 1s old: too young (could be crash-looping)
            (2, target.to_string(), Some(now - WATCH_MIN_AGE_100NS)), // exactly 5s old: passes
            (3, target.to_string(), Some(50_000_000)), // stale (< mtime - 1s): excluded
            (4, target.to_string(), None), // unknown creation time: excluded
            (5, target.to_string(), Some(now + 10_000_000)), // future timestamp: excluded
        ];
        let aged = fresh_target_pids_aged(&procs, target, mtime, now, WATCH_MIN_AGE_100NS, |p, t, c, m| {
            p == t && c.zip(m).is_some_and(|(c, m)| c + 10_000_000 < m)
        });
        assert_eq!(aged, vec![2]);
        assert!(!can_mark_passive_verified(true, &aged), "pending Stage 2 refresh must block passive verification");
        assert!(!can_mark_passive_verified(false, &[]));
        assert!(can_mark_passive_verified(false, &aged));
    }
}
