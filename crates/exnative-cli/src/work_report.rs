//! Reports the work a compiler run did, for checks that budget it.
//!
//! When `EXN_WORK_REPORT` names a file, the compiler asks the frontend's
//! VM to write the reductions it executed, the BEAM's count of work done,
//! to a scratch file named by `EXN_FRONTEND_WORK`, and then appends one
//! line to the report: `frontend` and the reductions, separated by a tab. Unlike time, the count does not change
//! with the load on the machine, so a check can compare it with a budget
//! (docs/plan_context/work-budgets.md).

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The file the user asks the compiler to append its report to.
pub(crate) const REPORT: &str = "EXN_WORK_REPORT";
/// The file the compiler asks the frontend's VM to write its reductions to.
pub(crate) const FRONTEND_WORK: &str = "EXN_FRONTEND_WORK";

/// The scratch file for the frontend's reductions when a report was asked
/// for, else `None`.
pub(crate) fn frontend_file(report: Option<&OsStr>, scratch: &Path) -> Option<PathBuf> {
    report
        .filter(|report| !report.is_empty())
        .map(|_| scratch.join("frontend.work"))
}

/// Appends the frontend's line to the report. The frontend must have
/// written its reductions: a run asked to report its work that reports
/// none is an error, not a run without work.
pub(crate) fn append_frontend(report: &Path, frontend_work: &Path) -> io::Result<()> {
    let text = fs::read_to_string(frontend_work).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("the frontend did not report its work: {error}"),
        )
    })?;
    let reductions: u64 = text.trim().parse().map_err(|error| {
        io::Error::other(format!(
            "the frontend reported its work as {text:?}: {error}"
        ))
    })?;
    let mut file = OpenOptions::new().create(true).append(true).open(report)?;
    writeln!(file, "frontend\t{reductions}")
}

#[cfg(test)]
mod tests {
    use super::{append_frontend, frontend_file};
    use crate::test_support::sandbox;
    use std::ffi::OsStr;
    use std::fs;
    use std::path::Path;

    #[test]
    fn asks_the_frontend_only_when_a_report_is_wanted() {
        let scratch = Path::new("/scratch");
        assert_eq!(frontend_file(None, scratch), None);
        assert_eq!(frontend_file(Some(OsStr::new("")), scratch), None);
        assert_eq!(
            frontend_file(Some(OsStr::new("/tmp/report")), scratch),
            Some(scratch.join("frontend.work"))
        );
    }

    #[test]
    fn appends_one_line_per_run() {
        let dir = sandbox();
        let report = dir.path().join("report");
        let work = dir.path().join("frontend.work");
        fs::write(&work, "784331115\n").unwrap();
        append_frontend(&report, &work).unwrap();
        fs::write(&work, "12\n").unwrap();
        append_frontend(&report, &work).unwrap();
        assert_eq!(
            fs::read_to_string(&report).unwrap(),
            "frontend\t784331115\nfrontend\t12\n"
        );
    }

    #[test]
    fn refuses_a_missing_or_malformed_count() {
        let dir = sandbox();
        let report = dir.path().join("report");
        let work = dir.path().join("frontend.work");
        let missing = append_frontend(&report, &work).unwrap_err();
        assert!(missing.to_string().contains("did not report its work"));
        fs::write(&work, "many\n").unwrap();
        let malformed = append_frontend(&report, &work).unwrap_err();
        assert!(malformed.to_string().contains("\"many\\n\""));
        assert!(!report.exists());
    }
}
