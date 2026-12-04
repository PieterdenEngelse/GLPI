//! This app's own systemd user unit: status, restart and journal, for the
//! three links on the home page.
//!
//! Each is the command an operator would type, run as this process's user:
//!
//!   systemctl --user status glpi-inv      # running? since when?
//!   systemctl --user restart glpi-inv     # after editing the env file
//!   journalctl --user -u glpi-inv -f      # live log
//!
//! `-f` cannot cross an HTTP request, so the journal is read in pages instead:
//! the first call returns the last lines plus journalctl's own cursor, and
//! each later call asks only for what came `--after-cursor`. Polled, that is
//! `-f`.
//!
//! Restart is the odd one: it stops the process answering the request. So
//! it is scheduled, not run - the reply goes out first, and a second later
//! `systemctl --user --no-block restart` queues the job with systemd. The
//! job lives in systemd, not in this process, so it completes after the
//! process it is stopping is gone.
use serde::Serialize;
use tokio::process::Command;

/// The unit the three commands act on.
pub const UNIT: &str = "glpi-inv.service";

/// How many lines the journal shows on first open, like `journalctl -n`.
const JOURNAL_FIRST_LINES: u32 = 200;

/// A command's output, verbatim, with its exit code.
#[derive(Debug, Serialize)]
pub struct Output {
    /// The command as it would be typed, so the window can show it.
    pub command: String,
    pub code: i32,
    pub output: String,
}

/// What the status link shows: the command's own text, plus the two facts a
/// restart is judged by.
#[derive(Debug, Serialize)]
pub struct Status {
    #[serde(flatten)]
    pub run: Output,
    /// `systemctl show -p MainPID`: changes on every restart, which is how
    /// the page knows the new process is up. 0 when the unit is not running.
    pub main_pid: u32,
    /// `systemctl show -p ActiveEnterTimestamp`: "since when?".
    pub active_since: String,
    /// Whether the process answering is the unit's main process. False for a
    /// dev backend run with `cargo run`: its restart link would restart the
    /// installed service, not itself, and the page says so.
    pub this_process: bool,
    /// Whether this backend may restart the unit (GLPI_INV_SERVICE_RESTART).
    pub restart_enabled: bool,
}

/// One page of the journal.
#[derive(Debug, Serialize)]
pub struct Journal {
    pub command: String,
    pub lines: Vec<String>,
    /// Pass back as `after` to get only newer lines. None when journalctl
    /// printed none, which happens when there was nothing new.
    pub cursor: Option<String>,
}

async fn run(program: &str, args: &[&str]) -> Result<Output, String> {
    let out = Command::new(program)
        .args(args)
        // systemctl pipes status into a pager and colours it when it thinks
        // a person is reading; neither belongs in a captured string.
        .env("SYSTEMD_PAGER", "")
        .env("SYSTEMD_COLORS", "0")
        .output()
        .await
        .map_err(|e| format!("could not run {program}: {e}"))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&err);
    }
    Ok(Output {
        command: format!("{program} {}", args.join(" ")),
        code: out.status.code().unwrap_or(-1),
        output: text,
    })
}

/// `systemctl --user status`. Its exit code is 3 for a stopped unit, which
/// is an answer, not a failure - so the code is passed through, not judged.
pub async fn status(restart_enabled: bool) -> Result<Status, String> {
    let run_out = run("systemctl", &["--user", "status", UNIT, "--no-pager", "-l"]).await?;
    let show = run(
        "systemctl",
        &[
            "--user",
            "show",
            UNIT,
            "-p",
            "MainPID",
            "-p",
            "ActiveEnterTimestamp",
        ],
    )
    .await?;
    let field = |name: &str| {
        show.output
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name}=")))
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let main_pid: u32 = field("MainPID").parse().unwrap_or(0);
    Ok(Status {
        run: run_out,
        main_pid,
        active_since: field("ActiveEnterTimestamp"),
        this_process: main_pid != 0 && main_pid == std::process::id(),
        restart_enabled,
    })
}

/// Queue a restart a second from now, after the caller's reply is sent.
/// Returns the command that will run. Failures after this point can only be
/// logged: nobody is waiting for them.
pub fn schedule_restart() -> String {
    let args = ["--user", "--no-block", "restart", UNIT];
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        match run("systemctl", &args).await {
            Ok(o) if o.code == 0 => tracing::warn!("restart of {UNIT} queued"),
            Ok(o) => tracing::error!("restart of {UNIT} refused ({}): {}", o.code, o.output),
            Err(e) => tracing::error!("restart of {UNIT}: {e}"),
        }
    });
    format!("systemctl {}", args.join(" "))
}

/// A journal cursor is printed by journalctl itself; anything else is
/// refused rather than passed to it. Its alphabet: `s=…;i=…;b=…;m=…;t=…;x=…`.
pub fn valid_cursor(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= 512
        && c.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'=' || b == b';')
}

/// The last lines, or with `after` only what came after that cursor.
pub async fn journal(after: Option<&str>) -> Result<Journal, String> {
    let first = JOURNAL_FIRST_LINES.to_string();
    let after_arg;
    let mut args = vec![
        "--user",
        "-u",
        UNIT,
        "--no-pager",
        "-o",
        "short-iso",
        "--show-cursor",
    ];
    match after {
        Some(c) => {
            if !valid_cursor(c) {
                return Err("not a journal cursor".into());
            }
            // One argument with `=`, so a cursor can never read as an option.
            after_arg = format!("--after-cursor={c}");
            args.push(&after_arg);
        }
        None => {
            args.push("-n");
            args.push(&first);
        }
    }
    let out = run("journalctl", &args).await?;
    let mut lines = Vec::new();
    let mut cursor = None;
    for l in out.output.lines() {
        if let Some(c) = l.strip_prefix("-- cursor: ") {
            cursor = Some(c.trim().to_string());
        } else if l != "-- No entries --" {
            lines.push(l.to_string());
        }
    }
    Ok(Journal {
        command: format!("journalctl --user -u {UNIT} -f"),
        lines,
        cursor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_real_cursor_is_accepted() {
        assert!(valid_cursor(
            "s=7aecdb48d2274b76a76f0cfe2496de6a;i=93c3b;b=9f938587a7a0439eb245d12308cbd270;m=237d3d3bb;t=661ca5774247d;x=e14373f8dbd4f6bb"
        ));
    }

    #[test]
    fn anything_that_could_be_an_option_is_refused() {
        assert!(!valid_cursor(""));
        assert!(!valid_cursor("--since=yesterday"));
        assert!(!valid_cursor("s=1; rm -rf /"));
        assert!(!valid_cursor(&"a".repeat(513)));
    }
}
