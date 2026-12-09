//! dist-gen: render every installer's file list from `dist/files.toml`.
//!
//! Installer plan 2.7c. One list of installed files; the nfpm contents, the
//! WiX components and install.sh's file section are generated from it, so a
//! new file is one entry and cannot be forgotten by one installer.
//!
//!   dist-gen <repo-root>      writes <repo-root>/dist/gen/
//!
//! Output (not committed):
//!   nfpm-contents.yaml   `contents:` for nfpm (.deb, .rpm, Arch)
//!   wix-files.wxs        a WiX v3 fragment, ComponentGroup "GlpiInvFiles"
//!   install-files.sh     files_system() / files_user() for install.sh
//!   tarball.tsv          what goes into the Linux tarball, from -> to
//!
//! Sources: `@bin` and `@env-template` come from the staging directory
//! `dist/stage/<os>/` (filled by `just dist`, phase 8); anything else is a
//! repo path and must exist now.
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    id: String,
    source: String,
    system: Option<String>,
    user: Option<String>,
    windows: Option<String>,
    mode: u32,
    group: Option<String>,
    config: bool,
    /// Register this file as a Windows service of that name (the MSI's
    /// ServiceInstall). Must match backend/src/winsvc.rs.
    windows_service: Option<String>,
}

const KEYS: &[&str] = &[
    "id", "source", "system", "user", "windows", "mode", "group", "config", "windows_service",
];

/// The MSI's directory roots, declared in dist/windows/glpi-inv.wxs.
const WIN_ROOTS: &[&str] = &["INSTALLFOLDER", "DATAFOLDER", "MENUFOLDER"];

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    let text = std::fs::read_to_string(root.join("dist/files.toml"))
        .unwrap_or_else(|e| die(&format!("reading dist/files.toml: {e}")));
    let entries = parse(&text).unwrap_or_else(|e| die(&e));
    if let Err(e) = check_sources(&entries, &root) {
        die(&e);
    }
    let out = root.join("dist/gen");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| die(&format!("{}: {e}", out.display())));
    for (name, body) in [
        ("nfpm-contents.yaml", nfpm(&entries)),
        ("wix-files.wxs", wix(&entries)),
        ("install-files.sh", install_sh(&entries)),
        ("tarball.tsv", tarball(&entries)),
    ] {
        std::fs::write(out.join(name), body)
            .unwrap_or_else(|e| die(&format!("writing {name}: {e}")));
        println!("wrote dist/gen/{name}");
    }
}

fn die(msg: &str) -> ! {
    eprintln!("dist-gen: {msg}");
    std::process::exit(1)
}

fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("files.toml: {e}"))?;
    let files = doc
        .get("file")
        .and_then(|f| f.as_array_of_tables())
        .ok_or("files.toml has no [[file]] entries")?;
    let mut out = Vec::new();
    let mut ids = BTreeSet::new();
    for (n, t) in files.iter().enumerate() {
        let at = |k: &str| format!("[[file]] #{}: {k}", n + 1);
        // A typo'd key would silently drop a destination - refuse it.
        for (k, _) in t.iter() {
            if !KEYS.contains(&k) {
                return Err(format!("{} is not a known key", at(k)));
            }
        }
        let s = |k: &str| t.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let id = s("id").ok_or_else(|| at("id is required"))?;
        if !ids.insert(id.clone()) {
            return Err(format!("id {id:?} is used twice"));
        }
        let source = s("source").ok_or_else(|| at("source is required"))?;
        let mode_s = s("mode").unwrap_or_else(|| "0644".into());
        let mode = u32::from_str_radix(&mode_s, 8)
            .ok()
            .filter(|m| *m <= 0o7777)
            .ok_or_else(|| at(&format!("mode {mode_s:?} is not octal")))?;
        let e = Entry {
            source,
            system: s("system"),
            user: s("user"),
            windows: s("windows"),
            mode,
            group: s("group"),
            config: t.get("config").and_then(|v| v.as_bool()).unwrap_or(false),
            windows_service: s("windows_service"),
            id,
        };
        if e.system.is_none() && e.user.is_none() && e.windows.is_none() {
            return Err(format!("{}: no destination at all", e.id));
        }
        if let Some(w) = &e.windows {
            if !WIN_ROOTS.iter().any(|r| w.starts_with(&format!("{r}\\"))) {
                return Err(format!(
                    "{}: windows must start with one of {} and a backslash",
                    e.id,
                    WIN_ROOTS.join(", ")
                ));
            }
        }
        if e.windows_service.is_some() && e.windows.is_none() {
            return Err(format!("{}: windows_service needs a windows destination", e.id));
        }
        if let Some(u) = &e.user {
            if !u.starts_with("~/") {
                return Err(format!("{}: user destination must start ~/", e.id));
            }
        }
        if let Some(sys) = &e.system {
            if !sys.starts_with('/') {
                return Err(format!("{}: system destination must be absolute", e.id));
            }
        }
        if e.mode & 0o004 != 0 && e.config {
            return Err(format!(
                "{}: a config file holds credentials and must not be world-readable",
                e.id
            ));
        }
        out.push(e);
    }
    Ok(out)
}

fn check_sources(entries: &[Entry], root: &Path) -> Result<(), String> {
    for e in entries {
        if !e.source.starts_with('@') && !root.join(&e.source).is_file() {
            return Err(format!("{}: source {} does not exist", e.id, e.source));
        }
        if e.source.starts_with('@') && !["@bin", "@env-template"].contains(&e.source.as_str()) {
            return Err(format!("{}: unknown source {}", e.id, e.source));
        }
    }
    Ok(())
}

/// Where a source is read from when building for `os` ("linux"/"windows").
fn staged(source: &str, os: &str) -> String {
    match source {
        "@bin" if os == "windows" => format!("dist/stage/{os}/glpi-inv.exe"),
        "@bin" => format!("dist/stage/{os}/glpi-inv"),
        "@env-template" => format!("dist/stage/{os}/env"),
        other => other.to_string(),
    }
}

/// Inside the Linux tarball: the two staged files at the top, repo files at
/// their repo paths.
fn in_tarball(source: &str) -> String {
    match source {
        "@bin" => "glpi-inv".into(),
        "@env-template" => "env".into(),
        other => other.to_string(),
    }
}

const HEADER: &str = "generated by tools/dist-gen from dist/files.toml - do not edit";

fn nfpm(entries: &[Entry]) -> String {
    let mut s = format!("# {HEADER}\ncontents:\n");
    for e in entries {
        let Some(dst) = &e.system else { continue };
        let _ = writeln!(s, "  - src: {}", staged(&e.source, "linux"));
        let _ = writeln!(s, "    dst: {dst}");
        if e.config {
            let _ = writeln!(s, "    type: config|noreplace");
        }
        let _ = writeln!(s, "    file_info:");
        let _ = writeln!(s, "      mode: 0{:o}", e.mode);
        let _ = writeln!(s, "      owner: root");
        let _ = writeln!(s, "      group: {}", e.group.as_deref().unwrap_or("root"));
    }
    s
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// WiX v3 as msitools' wixl reads it (the MSI is built on Linux): no
/// `Directory` or `NeverOverwrite` attribute on a Component, so components
/// sit in a DirectoryRef per root and the group only references them. A
/// config file is `Permanent` (kept on uninstall); not replacing it on
/// upgrade is Windows Installer's own rule for an unversioned file modified
/// since install. Sources use forward slashes, which wixl needs and WiX
/// accepts.
fn wix(entries: &[Entry]) -> String {
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- {HEADER} -->\n\
         <Wix xmlns=\"http://schemas.microsoft.com/wix/2006/wi\">\n  <Fragment>\n"
    );
    let win: Vec<_> = entries
        .iter()
        .filter_map(|e| e.windows.as_ref().map(|w| (e, w.split_once('\\').expect("checked"))))
        .collect();
    for root in WIN_ROOTS {
        let here: Vec<_> = win.iter().filter(|(_, (r, _))| r == root).collect();
        if here.is_empty() {
            continue;
        }
        let _ = writeln!(s, "    <DirectoryRef Id=\"{root}\">");
        for (e, (_, name)) in here {
            let id = e.id.replace('-', "_");
            let keep = if e.config { " Permanent=\"yes\"" } else { "" };
            let _ = writeln!(
                s,
                "      <Component Id=\"c_{id}\" Guid=\"*\" Win64=\"yes\"{keep}>\n        \
                 <File Id=\"f_{id}\" Source=\"{}\" Name=\"{}\" KeyPath=\"yes\" />",
                xml(&staged(&e.source, "windows")),
                xml(name)
            );
            if let Some(svc) = &e.windows_service {
                // Account and arguments: backend/src/winsvc.rs (install()).
                let _ = writeln!(
                    s,
                    "        <ServiceInstall Id=\"si_{id}\" Name=\"{svc}\" DisplayName=\"{svc}\" \
                     Description=\"glpi-inv - which GLPI inventory agents stopped reporting\" \
                     Type=\"ownProcess\" Start=\"demand\" ErrorControl=\"normal\" \
                     Account=\"NT AUTHORITY\\LocalService\" Arguments=\"run-service\" />\n        \
                     <ServiceControl Id=\"sc_{id}\" Name=\"{svc}\" Stop=\"both\" Remove=\"uninstall\" Wait=\"yes\" />"
                );
            }
            let _ = writeln!(s, "      </Component>");
        }
        let _ = writeln!(s, "    </DirectoryRef>");
    }
    s += "    <ComponentGroup Id=\"GlpiInvFiles\">\n";
    for (e, _) in &win {
        let _ = writeln!(s, "      <ComponentRef Id=\"c_{}\" />", e.id.replace('-', "_"));
    }
    s += "    </ComponentGroup>\n  </Fragment>\n</Wix>\n";
    s
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn install_sh(entries: &[Entry]) -> String {
    let mut s = format!(
        "# {HEADER}\n# put SRC DEST MODE GROUP CONFIG - defined by install.sh; SRC is relative\n\
         # to the unpacked tarball, CONFIG=1 means install only if DEST is absent.\n"
    );
    for (func, pick) in [
        ("files_system", (|e: &Entry| e.system.clone()) as fn(&Entry) -> Option<String>),
        ("files_user", |e: &Entry| e.user.clone()),
    ] {
        let _ = writeln!(s, "{func}() {{");
        for e in entries {
            let Some(dst) = pick(e) else { continue };
            let dst = match dst.strip_prefix("~/") {
                Some(rest) => format!("\"$HOME\"/{}", sh_quote(rest)),
                None => sh_quote(&dst),
            };
            let group = if func == "files_system" {
                e.group.as_deref().unwrap_or("")
            } else {
                ""
            };
            let _ = writeln!(
                s,
                "    put {} {dst} 0{:o} {} {}",
                sh_quote(&in_tarball(&e.source)),
                e.mode,
                sh_quote(group),
                u8::from(e.config)
            );
        }
        let _ = writeln!(s, "}}");
    }
    s
}

fn tarball(entries: &[Entry]) -> String {
    let mut s = format!("# {HEADER}\n# from (repo root)\tto (in the tarball)\n");
    for e in entries.iter().filter(|e| e.system.is_some() || e.user.is_some()) {
        let _ = writeln!(s, "{}\t{}", staged(&e.source, "linux"), in_tarball(&e.source));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r#"
[[file]]
id = "binary"
source = "@bin"
system = "/usr/bin/glpi-inv"
user = "~/.local/lib/glpi-inv/glpi-inv"
windows = "INSTALLFOLDER\\glpi-inv.exe"
mode = "0755"

[[file]]
id = "env"
source = "@env-template"
system = "/etc/glpi-inv/env"
user = "~/.config/glpi-inv/env"
windows = "DATAFOLDER\\env"
mode = "0640"
group = "glpi-inv"
config = true
"#;

    #[test]
    fn the_real_list_parses_and_its_sources_exist() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = std::fs::read_to_string(root.join("dist/files.toml")).unwrap();
        let e = parse(&text).unwrap();
        check_sources(&e, &root).unwrap();
        assert!(e.iter().any(|e| e.source == "@bin"));
    }

    #[test]
    fn every_output_carries_every_destination() {
        let e = parse(OK).unwrap();
        let n = nfpm(&e);
        assert!(n.contains("dst: /usr/bin/glpi-inv") && n.contains("mode: 0755"));
        assert!(n.contains("dst: /etc/glpi-inv/env\n    type: config|noreplace"));
        assert!(n.contains("group: glpi-inv"));
        let w = wix(&e);
        assert!(w.contains("<DirectoryRef Id=\"INSTALLFOLDER\">") && w.contains("Name=\"glpi-inv.exe\""));
        assert!(w.contains("Source=\"dist/stage/windows/glpi-inv.exe\""));
        assert!(w.contains("<DirectoryRef Id=\"DATAFOLDER\">\n      <Component Id=\"c_env\" Guid=\"*\" Win64=\"yes\" Permanent=\"yes\">"));
        assert!(w.contains("<ComponentRef Id=\"c_binary\" />") && w.contains("<ComponentRef Id=\"c_env\" />"));
        // wixl refuses these on a Component.
        assert!(!w.contains("Directory=\"") && !w.contains("NeverOverwrite"));
        let i = install_sh(&e);
        assert!(i.contains("put 'glpi-inv' '/usr/bin/glpi-inv' 0755 '' 0"));
        assert!(i.contains("put 'env' '/etc/glpi-inv/env' 0640 'glpi-inv' 1"));
        assert!(i.contains("put 'env' \"$HOME\"/'.config/glpi-inv/env' 0640 '' 1"));
    }

    #[test]
    fn mistakes_are_refused() {
        let bad = |s: &str| parse(s).unwrap_err();
        assert!(bad("[[file]]\nid=\"a\"\nsource=\"x\"\nsytem=\"/x\"\n").contains("not a known key"));
        assert!(bad("[[file]]\nid=\"a\"\nsource=\"x\"\n").contains("no destination"));
        assert!(bad("[[file]]\nid=\"a\"\nsource=\"x\"\nsystem=\"/x\"\n[[file]]\nid=\"a\"\nsource=\"y\"\nsystem=\"/y\"\n").contains("twice"));
        assert!(bad("[[file]]\nid=\"a\"\nsource=\"x\"\nsystem=\"/x\"\nmode=\"0999\"\n").contains("octal"));
        assert!(bad("[[file]]\nid=\"a\"\nsource=\"x\"\nsystem=\"/x\"\nmode=\"0644\"\nconfig=true\n").contains("world-readable"));
        assert!(bad("[[file]]\nid=\"a\"\nsource=\"x\"\nwindows=\"C:\\\\x\"\n").contains("INSTALLFOLDER"));
        assert!(bad("[[file]]\nid=\"a\"\nsource=\"x\"\nsystem=\"/x\"\nwindows_service=\"s\"\n").contains("needs a windows"));
        assert!(bad("[[file]]\nid=\"a\"\nsource=\"x\"\nuser=\"/home/x\"\n").contains("~/"));
    }

    #[test]
    fn a_missing_repo_source_is_refused() {
        let e = parse("[[file]]\nid=\"a\"\nsource=\"no/such/file\"\nsystem=\"/x\"\n").unwrap();
        assert!(check_sources(&e, Path::new(".")).unwrap_err().contains("does not exist"));
    }

    #[test]
    fn shell_quoting_survives_a_quote() {
        assert_eq!(sh_quote("a'b"), "'a'\\''b'");
    }
}
