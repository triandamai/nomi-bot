//! Starting what a project's crew built, on this computer, when a person asks. See ADR 0027.
//! These are engine methods and not commands, so agents and paired devices cannot reach them.

use crate::NomiBotEngine;
use nomibot_core::*;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::sync::Notify;

const MAX_LINES: usize = 500;
const MAX_LINE_BYTES: u64 = 4_096;
/// Time to close by itself before it is ended.
const STOP_LIMIT: Duration = Duration::from_secs(3);

/// How a project can be tried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunTarget {
    /// Starts a program. `script` is what the project says the command does.
    Command {
        command: String,
        script: Option<String>,
    },
    /// Opens in a browser without starting anything.
    Page(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Running,
    Finished,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRun {
    pub command: String,
    pub state: RunState,
    /// The newest lines, oldest first.
    pub lines: Vec<String>,
    /// Where the program can be opened on this computer.
    pub address: Option<String>,
    /// Goes up with every change.
    pub revision: u64,
}

struct RunData {
    command: String,
    state: RunState,
    lines: VecDeque<String>,
    address: Option<String>,
    revision: u64,
}

struct Running {
    data: Mutex<RunData>,
    /// The program and everything it started share this number while it runs.
    group: Mutex<Option<u32>>,
    stop: Notify,
}

impl Running {
    fn add_line(&self, raw: &[u8]) {
        let line = clean_line(&String::from_utf8_lossy(raw));
        let mut data = self.data.lock().unwrap();
        if data.address.is_none() {
            data.address = local_address(&line);
        }
        data.lines.push_back(line);
        while data.lines.len() > MAX_LINES {
            data.lines.pop_front();
        }
        data.revision += 1;
    }

    fn end(&self, state: RunState) {
        let mut data = self.data.lock().unwrap();
        data.state = state;
        data.address = None;
        data.revision += 1;
    }

    fn kill_now(&self) {
        if let Some(group) = self.group.lock().unwrap().take() {
            signal_group(group, true);
        }
    }
}

/// The newest run of each project. Everything still running ends with Nomi.
#[derive(Default)]
pub(crate) struct ProjectRuns(Mutex<HashMap<String, Arc<Running>>>);

impl ProjectRuns {
    fn stop_all(&self) {
        for run in self.0.lock().unwrap().values() {
            run.kill_now();
        }
    }
}

impl Drop for ProjectRuns {
    fn drop(&mut self) {
        self.stop_all();
    }
}

#[cfg(unix)]
fn signal_group(group: u32, force: bool) {
    let _ = std::process::Command::new("kill")
        .args([if force { "-KILL" } else { "-TERM" }, "--"])
        .arg(format!("-{group}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Windows has no gentle way to end a program without a window.
#[cfg(not(unix))]
fn signal_group(group: u32, _force: bool) {
    let _ = std::process::Command::new("taskkill")
        .args(["/T", "/F", "/PID", &group.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Settings that can hold a key, which a project's code has no reason to read.
fn is_private(name: &str) -> bool {
    let name = name.to_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"]
        .iter()
        .any(|word| name.contains(word))
}

/// Removes colors, control characters, overwritten progress text, and keys.
fn clean_line(raw: &str) -> String {
    let raw = raw.trim_end_matches(['\n', '\r']);
    let raw = raw.rsplit('\r').next().unwrap_or(raw);
    let mut text = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next_if_eq(&'[').is_some() {
                // The letter that ends the code.
                chars.by_ref().find(|c| ('@'..='~').contains(c));
            }
        } else if c == '\t' {
            text.push_str("    ");
        } else if !c.is_control() {
            text.push(c);
        }
    }
    mask_secrets_in_text(&text)
}

/// Reads an address only when it is on this computer.
fn local_url(address: &str) -> Option<reqwest::Url> {
    let mut url = reqwest::Url::parse(address).ok()?;
    let host = url.host_str()?.to_owned();
    if host == "0.0.0.0" || host == "[::]" {
        url.set_host(Some("localhost")).ok()?;
    } else if !matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
        return None;
    }
    let plain = url.username().is_empty() && url.password().is_none();
    (plain && matches!(url.scheme(), "http" | "https")).then_some(url)
}

/// Whether a page is served by this computer.
pub fn is_local_address(address: &str) -> bool {
    local_url(address).is_some()
}

/// The first web address in a line that is on this computer. Others are never offered.
fn local_address(line: &str) -> Option<String> {
    line.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '(' | ')'))
        .filter(|word| word.starts_with("http://") || word.starts_with("https://"))
        .find_map(|word| local_url(word.trim_end_matches(['.', ',', ';'])))
        .map(|url| url.to_string())
}

/// A real file or folder, not a link that could lead elsewhere.
fn is_real(path: &Path, folder: bool) -> bool {
    path.symlink_metadata()
        .is_ok_and(|found| if folder { found.is_dir() } else { found.is_file() })
}

fn package_target(folder: &Path) -> Option<RunTarget> {
    let file = std::fs::File::open(folder.join("package.json")).ok()?;
    let package: serde_json::Value =
        serde_json::from_reader(std::io::Read::take(file, 1_000_000)).ok()?;
    let (name, script) = ["dev", "start"]
        .iter()
        .find_map(|name| Some((name, package["scripts"][name].as_str()?)))?;
    let manager = [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
    ]
    .iter()
    .find(|(lock, _)| is_real(&folder.join(lock), false))
    .map_or("npm", |(_, manager)| manager);
    let needs = ["dependencies", "devDependencies"]
        .iter()
        .any(|key| package[key].as_object().is_some_and(|d| !d.is_empty()));
    let install = if needs && !folder.join("node_modules").is_dir() {
        format!("{manager} install && ")
    } else {
        String::new()
    };
    Some(RunTarget::Command {
        command: format!("{install}{manager} run {name}"),
        script: Some(script.to_owned()),
    })
}

fn find_target(folder: &Path) -> Option<RunTarget> {
    let has = |name: &str| is_real(&folder.join(name), false);
    let command = |command: &str| {
        Some(RunTarget::Command {
            command: command.to_owned(),
            script: None,
        })
    };
    if has("package.json") {
        if let Some(target) = package_target(folder) {
            return Some(target);
        }
    }
    if has("Cargo.toml") && is_real(&folder.join("src"), true) && has("src/main.rs") {
        return command("cargo run");
    }
    if has("go.mod") && has("main.go") {
        return command("go run .");
    }
    if has("manage.py") {
        return command("python3 manage.py runserver");
    }
    if has("main.py") {
        return command("python3 main.py");
    }
    has("index.html").then(|| RunTarget::Page(folder.join("index.html")))
}

async fn read_lines(from: impl AsyncRead + Unpin, run: Arc<Running>) {
    let mut reader = BufReader::new(from);
    let mut line = Vec::new();
    // A very long line is shown in pieces, so it can never fill the memory.
    while let Ok(1..) = (&mut reader)
        .take(MAX_LINE_BYTES)
        .read_until(b'\n', &mut line)
        .await
    {
        run.add_line(&line);
        line.clear();
    }
}

async fn watch(mut child: tokio::process::Child, run: Arc<Running>) {
    let group = child.id();
    let output = child.stdout.take().map(|o| tokio::spawn(read_lines(o, run.clone())));
    let errors = child.stderr.take().map(|e| tokio::spawn(read_lines(e, run.clone())));
    let mut stopped = false;
    let ended = tokio::select! {
        ended = child.wait() => ended,
        _ = run.stop.notified() => {
            stopped = true;
            if let Some(group) = group {
                signal_group(group, false);
            }
            match tokio::time::timeout(STOP_LIMIT, child.wait()).await {
                Ok(ended) => ended,
                Err(_) => {
                    run.kill_now();
                    child.wait().await
                }
            }
        }
    };
    // Helpers can outlive the program that started them.
    run.kill_now();
    for reader in [output, errors].into_iter().flatten() {
        let _ = tokio::time::timeout(Duration::from_secs(2), reader).await;
    }
    run.end(match ended {
        _ if stopped => RunState::Stopped,
        Ok(status) if status.success() => RunState::Finished,
        _ => RunState::Failed,
    });
}

impl NomiBotEngine {
    /// How the project can be tried now, or nothing when there is nothing to start yet.
    pub fn run_target(&self, project_id: &str) -> Result<Option<RunTarget>, CoreError> {
        let folder = self.project_folder(project_id)?;
        Ok(folder.and_then(|folder| find_target(&folder)))
    }

    /// Starts `command` with the person's own access. It must be the one `run_target` gives
    /// now, so nothing starts that the person was not shown. Needs a Tokio runtime.
    pub fn start_project_run(&self, project_id: &str, command: &str) -> Result<(), CoreError> {
        let folder = self.project_folder(project_id)?;
        let current = folder.as_deref().and_then(find_target);
        let (Some(folder), Some(RunTarget::Command { command: now, .. })) = (folder, current)
        else {
            return Err(CoreError::conflict("There is nothing to run yet.", None));
        };
        if now != command {
            return Err(CoreError::conflict(
                "How this project starts has changed. Look at the new command, then press Run.",
                None,
            ));
        }
        let mut runs = self.project_runs.0.lock().unwrap();
        let old = runs.get(project_id).map(|run| {
            let data = run.data.lock().unwrap();
            (data.state, data.revision)
        });
        if matches!(old, Some((RunState::Running, _))) {
            return Err(CoreError::conflict("This project is already running.", None));
        }

        #[cfg(unix)]
        let mut program = tokio::process::Command::new("sh");
        #[cfg(unix)]
        program.arg("-c").process_group(0);
        #[cfg(not(unix))]
        let mut program = tokio::process::Command::new("cmd");
        #[cfg(not(unix))]
        program.arg("/C");
        program
            .arg(command)
            .current_dir(&folder)
            .env("PYTHONUNBUFFERED", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Ok(path) = std::env::join_paths(nomibot_agent::program_dirs()) {
            program.env("PATH", path);
        }
        for (name, _) in std::env::vars_os() {
            if is_private(&name.to_string_lossy()) {
                program.env_remove(name);
            }
        }
        let child = program
            .spawn()
            .map_err(|_| CoreError::runtime("The project could not be started.", true))?;
        let run = Arc::new(Running {
            group: Mutex::new(child.id()),
            stop: Notify::new(),
            data: Mutex::new(RunData {
                command: command.to_owned(),
                state: RunState::Running,
                lines: VecDeque::new(),
                address: None,
                revision: old.map_or(0, |(_, revision)| revision) + 1,
            }),
        });
        runs.insert(project_id.to_owned(), run.clone());
        tokio::spawn(watch(child, run));
        Ok(())
    }

    /// The project's newest run, until Nomi closes.
    pub fn project_run(&self, project_id: &str) -> Option<ProjectRun> {
        let runs = self.project_runs.0.lock().unwrap();
        let data = runs.get(project_id)?.data.lock().unwrap();
        Some(ProjectRun {
            command: data.command.clone(),
            state: data.state,
            lines: data.lines.iter().cloned().collect(),
            address: data.address.clone(),
            revision: data.revision,
        })
    }

    /// Lets a page ask often without copying the console.
    pub fn project_run_revision(&self, project_id: &str) -> Option<u64> {
        let runs = self.project_runs.0.lock().unwrap();
        let revision = runs.get(project_id)?.data.lock().unwrap().revision;
        Some(revision)
    }

    /// Asks the program and everything it started to close, then ends what is left.
    pub fn stop_project_run(&self, project_id: &str) {
        if let Some(run) = self.project_runs.0.lock().unwrap().get(project_id) {
            run.stop.notify_one();
        }
    }

    /// Ends every run at once, for when Nomi closes.
    pub fn stop_all_project_runs(&self) {
        self.project_runs.stop_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_on_this_computer_are_offered() {
        for (line, address) in [
            ("Local: http://localhost:3000", Some("http://localhost:3000/")),
            ("on 'http://0.0.0.0:8000/'.", Some("http://localhost:8000/")),
            ("http://127.0.0.1:80/a?b=c, ok", Some("http://127.0.0.1/a?b=c")),
            ("http://[::1]:5000", Some("http://[::1]:5000/")),
            ("http://localhost.example.com", None),
            ("http://localhost:80@example.com/", None),
            ("http://me@localhost/", None),
            ("see https://example.com then http://localhost:1", Some("http://localhost:1/")),
            ("file:///etc/passwd", None),
        ] {
            assert_eq!(local_address(line).as_deref(), address, "{line}");
        }
    }

    #[test]
    fn console_lines_are_plain_text() {
        assert_eq!(clean_line("\u{1b}[1;32mok\u{1b}[0m\tdone\r\n"), "ok    done");
        assert_eq!(clean_line("10%\r50%\r100%\n"), "100%");
        assert_eq!(clean_line("kopi ☕\u{7}\u{1b}"), "kopi ☕");
    }

    #[test]
    fn keys_are_not_passed_on() {
        assert!(is_private("OPENAI_API_KEY") && is_private("gh_token") && is_private("DB_PASSWORD"));
        assert!(!is_private("PATH") && !is_private("HOME"));
    }
}
