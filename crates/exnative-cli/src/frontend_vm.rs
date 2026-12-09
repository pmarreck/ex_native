//! The command that starts the Erlang VM running the Elixir frontend.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// When a scheduler of the VM runs out of work it spins on its CPU for a
/// while by default, so that new work starts sooner. The frontend runs
/// mostly one process at a time, so on a machine with many cores the
/// spinning costs CPU without shortening the run: on a 128-thread machine
/// it was about 40% of the CPU of the Logger application's check, at the
/// same wall time (docs/plan_context/check-timeouts.md). This turns it off
/// for normal, dirty CPU and dirty IO schedulers.
const QUIET_SCHEDULERS: &str = "+sbwt none +sbwtdcpu none +sbwtdio none";

/// `elixir`, with the VM's schedulers told not to spin. Erlang reads
/// `ERL_AFLAGS` before every other source of flags, so a setting the user
/// gives in `ERL_FLAGS`, `ELIXIR_ERL_OPTIONS` or `ERL_ZFLAGS`, or in their
/// own `ERL_AFLAGS`, which follows these flags, takes precedence.
pub(crate) fn command(elixir: &Path, ambient_aflags: Option<OsString>) -> Command {
    let mut flags = OsString::from(QUIET_SCHEDULERS);
    if let Some(ambient) = ambient_aflags.filter(|value| !value.is_empty()) {
        flags.push(" ");
        flags.push(ambient);
    }
    let mut command = Command::new(elixir);
    command.env("ERL_AFLAGS", flags);
    command
}

#[cfg(test)]
mod tests {
    use super::{QUIET_SCHEDULERS, command};
    use std::ffi::{OsStr, OsString};
    use std::path::Path;
    use std::process::Command;

    fn aflags(command: &Command) -> Option<&OsStr> {
        command
            .get_envs()
            .find(|(name, _)| *name == "ERL_AFLAGS")
            .and_then(|(_, value)| value)
    }

    #[test]
    fn tells_the_schedulers_not_to_spin() {
        let quiet = command(Path::new("elixir"), None);
        assert_eq!(quiet.get_program(), "elixir");
        assert_eq!(aflags(&quiet), Some(OsStr::new(QUIET_SCHEDULERS)));
        assert_eq!(QUIET_SCHEDULERS, "+sbwt none +sbwtdcpu none +sbwtdio none");
    }

    #[test]
    fn lets_the_users_own_flags_follow_and_win() {
        let followed = command(Path::new("elixir"), Some(OsString::from("+sbwt short")));
        assert_eq!(
            aflags(&followed),
            Some(OsStr::new(
                "+sbwt none +sbwtdcpu none +sbwtdio none +sbwt short"
            ))
        );
        let empty = command(Path::new("elixir"), Some(OsString::new()));
        assert_eq!(aflags(&empty), Some(OsStr::new(QUIET_SCHEDULERS)));
    }
}
