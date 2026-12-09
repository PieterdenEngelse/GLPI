//! Running scripts/db-copy-test.sh, and nothing else.
//!
//! The "copy db to testdb" button on the Maria tab: replace everything on
//! the TEST MariaDB (port 3307, mysql-test.service) with a fresh copy of the
//! main one. The same shape as db_restart.rs, deliberately - every decision
//! is in the script, where it can be read and run by hand, and this module
//! only finds it, runs it and returns what it said, verbatim, with its exit
//! code. See docs/claude/test-db-copy.md.
//!
//! WHAT IT WRITES. Only the test server. The main server - GLPI's - is read
//! once, by mariadb-dump. The script refuses before dropping anything unless
//! the target reports port 3307 and a different datadir from the main one,
//! so a misconfigured socket path cannot reach GLPI's database.
use std::path::PathBuf;

use serde::Serialize;

/// What a run said. `code` is the script's own exit status: 0 done (or the
/// preview), 2 refused by a safety check, 3 not possible here, 4 failed
/// partway - the test copy may be incomplete and the cure is to run again.
#[derive(Debug, Serialize)]
pub struct Run {
    pub code: i32,
    pub output: String,
    /// Which script ran, so the page can name it.
    pub script: String,
    /// True when DRY_RUN was set: nothing changed.
    pub preview: bool,
}

/// One copy at a time. Two overlapping runs would each drop and reload the
/// same databases, interleaved, and the second's table count check would be
/// comparing against a load the first was still doing. A copy takes ~20 to
/// 30 seconds here (measured 2026-11-30: 21 s into an empty target, 27 s
/// over a full one), which is long enough for a second click to happen.
static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Where the script is: GLPI_INV_COPY_SCRIPT, then beside the installed
/// binary (`just deploy` copies it there), then the repo's own copy for a
/// `cargo run` from the tree. The same order as db_restart::script_path.
pub fn script_path() -> Option<PathBuf> {
    if let Some(p) = crate::settings::var("GLPI_INV_COPY_SCRIPT") {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("db-copy-test.sh")));
    if let Some(p) = beside {
        if p.is_file() {
            return Some(p);
        }
    }
    let in_repo = PathBuf::from("scripts/db-copy-test.sh");
    in_repo.is_file().then_some(in_repo)
}

/// Run it, or say why it was not run.
///
/// `Err` is for the cases where the script never started: not found, or a
/// copy already in progress. A script that ran and refused is `Ok` with its
/// own exit code, because what it printed is the explanation.
pub async fn run(preview: bool) -> Result<Run, String> {
    let script = script_path().ok_or_else(|| {
        "scripts/db-copy-test.sh was not found beside the binary or in the working \
         directory. `just deploy` installs it; set GLPI_INV_COPY_SCRIPT to point at \
         it instead."
            .to_string()
    })?;
    // A preview takes the lock too: it is quick, and a preview printed while
    // a copy is mid-drop would list a half-emptied server as the state.
    let _guard = RUNNING
        .try_lock()
        .map_err(|_| "A copy is already running. Wait for it to finish.".to_string())?;
    run_script(&script, preview, &[]).await
}

/// The same, with the script named outright, so tests do not depend on the
/// working directory. `env` is set on the child only - a test pointing the
/// script at a fake socket must not change this process's environment,
/// which other tests read concurrently.
async fn run_script(
    script: &std::path::Path,
    preview: bool,
    env: &[(&str, &str)],
) -> Result<Run, String> {
    let mut cmd = tokio::process::Command::new(script);
    cmd.envs(env.iter().copied());
    if preview {
        cmd.env("DRY_RUN", "1");
    }
    cmd.stderr(std::process::Stdio::piped());
    cmd.stdout(std::process::Stdio::piped());

    let out = cmd
        .output()
        .await
        .map_err(|e| format!("could not run {}: {e}", script.display()))?;

    let mut output = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() {
        output.push_str(&err);
    }

    Ok(Run {
        // 128+signal if it was killed, which the script cannot report itself.
        code: out.status.code().unwrap_or(-1),
        output,
        script: script.display().to_string(),
        preview,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_script() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/db-copy-test.sh")
    }

    /// The file is there and executable - a chmod lost in a commit fails here
    /// rather than at the first click.
    #[test]
    fn the_script_is_in_the_repo_and_runnable() {
        let p = repo_script();
        assert!(p.is_file(), "{} is missing", p.display());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&p).expect("stat").permissions().mode();
            assert!(mode & 0o111 != 0, "{} is not executable", p.display());
        }
    }

    /// Pointed at a socket that does not exist, it must stop with 3 before
    /// touching anything - the "test server is not running" answer. Runs
    /// without any database, so it holds in CI as well as here.
    #[tokio::test]
    async fn a_missing_test_server_is_not_possible_rather_than_a_failure() {
        let r = run_script(
            &repo_script(),
            true,
            &[
                ("TEST_SOCKET", "/nonexistent/db-copy-test.sock"),
                ("MAIN_SOCKET", "/nonexistent/db-copy-main.sock"),
            ],
        )
        .await
        .expect("ran");
        assert_eq!(r.code, 3, "output was: {}", r.output);
    }
}
