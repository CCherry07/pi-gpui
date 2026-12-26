//! Installed pi: discovery, version gating and starting `pi --mode rpc`.
//!
//! Everything here blocks; call it from a background task.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
#[cfg(not(target_os = "windows"))]
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use futures::channel::mpsc;

pub use pi_gpui_host::sessions::Launch;

use crate::jsonl::{JsonlMessage, JsonlProcess};
use crate::{machine, place, remote_path};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(not(target_os = "windows"))]
const SHELL_PATH_CACHE_TTL: Duration = Duration::from_secs(2);
#[cfg(not(target_os = "windows"))]
const SHELL_PATH_MARKER: &str = "__PI_CODE_PATH__=";

/// Where `node` lives when it is not next to pi (mise, fnm, or pi's own
/// installer with the user's node), by pi executable: each setup can run
/// another pi. Looking it up can need a login shell, so `check_installation`
/// does that in the background and spawning pi only reads the answer.
static NODE_DIRECTORY: RwLock<Vec<(PathBuf, Option<NodeDirectory>)>> = RwLock::new(Vec::new());

#[cfg(not(target_os = "windows"))]
struct CachedShellPath {
    interactive: bool,
    shell: OsString,
    inherited_path: Option<OsString>,
    started: Instant,
    value: Arc<OnceLock<Option<OsString>>>,
}

#[cfg(not(target_os = "windows"))]
static SHELL_PATH_CACHE: Mutex<Vec<CachedShellPath>> = Mutex::new(Vec::new());

/// The directory of the `node` pi should run with, and where it goes in the
/// child's PATH.
#[derive(Clone, Debug, PartialEq)]
struct NodeDirectory {
    directory: PathBuf,
    /// The inherited PATH entry whose other `node` would win; ours goes right
    /// before it. `None`: no other node is ahead of ours.
    before: Option<PathBuf>,
}

/// Field order makes the derived ordering compare major, then minor, then patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// Finds the first `x.y.z` in `text`, ignoring prefixes such as `v` or `pi `.
    pub fn find_in(text: &str) -> Option<Self> {
        text.split(|character: char| !(character.is_ascii_digit() || character == '.'))
            .find_map(|candidate| {
                let mut parts = candidate.split('.');
                let major = parts.next()?.parse().ok()?;
                let minor = parts.next()?.parse().ok()?;
                let patch = parts.next()?.parse().ok()?;
                Some(Self {
                    major,
                    minor,
                    patch,
                })
            })
    }

    pub fn app() -> Self {
        Self {
            major: env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap_or(0),
            minor: env!("CARGO_PKG_VERSION_MINOR").parse().unwrap_or(0),
            patch: env!("CARGO_PKG_VERSION_PATCH").parse().unwrap_or(0),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The oldest pi the app supports. Newer pi versions with the same major are
/// supported too; a new major is not (see docs/APP_PRINCIPLES.md).
pub const MIN_PI: Version = Version {
    major: 1,
    minor: 0,
    patch: 0,
};

/// The newest pi minor the app was tested with. Newer minors of the same
/// major still run, with a note that they are untested.
pub const TESTED_PI: Version = Version {
    major: 1,
    minor: 10,
    patch: 0,
};

/// Whether this app supports `pi`: at least `MIN_PI`, same major.
pub fn supports(pi: Version) -> bool {
    pi >= MIN_PI && pi.major == MIN_PI.major
}

/// Supported, but newer than anything the app was tested with.
pub fn is_untested(pi: Version) -> bool {
    (pi.major, pi.minor) > (TESTED_PI.major, TESTED_PI.minor)
}

/// The app's pi support as JSON, published next to each release so the
/// updater can tell which release fits the installed pi.
pub fn compatibility_json() -> String {
    serde_json::json!({
        "app": env!("CARGO_PKG_VERSION"),
        "pi": {
            "min": MIN_PI.to_string(),
            "major": MIN_PI.major,
            "tested": format!("{}.{}", TESTED_PI.major, TESTED_PI.minor),
        },
    })
    .to_string()
}

/// Runtime flavor detected from `pi --help`.
///
/// We classify via `--help` rather than inspecting the executable's extension
/// or shebang because `@pi-rs/cli` installed via npm is a Node wrapper around
/// native `pi-rs`, and `pi --version` prints plain `pi X.Y.Z`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PiFlavor {
    PiRs,
    UpstreamJs,
    #[default]
    Unknown,
}

/// Pure classifier for `pi --help` output.
pub fn detect_flavor_from_help(help_stdout: &str) -> PiFlavor {
    let has_pi_rs_flag =
        help_stdout.contains("--acp") || help_stdout.contains("--permission-mode");
    let has_pi_rs_command = help_stdout.lines().any(|line| {
        let mut tokens = line.split_whitespace();
        matches!(tokens.next(), Some("mcp" | "plugin" | "doctor")) && tokens.next().is_some()
    });
    if has_pi_rs_flag || (help_stdout.contains("Commands:") && has_pi_rs_command) {
        return PiFlavor::PiRs;
    }
    let looks_like_help = help_stdout.contains("Usage:") || help_stdout.contains("Options:");
    if looks_like_help
        && (help_stdout.contains("--mode")
            || help_stdout.contains("--provider")
            || help_stdout.contains("--model"))
    {
        return PiFlavor::UpstreamJs;
    }
    PiFlavor::Unknown
}

#[derive(Clone, Debug)]
pub struct CancelHandle {
    cancelled: Arc<AtomicBool>,
}

impl CancelHandle {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
}

/// A running local `pi` subprocess that can be cancelled from another thread or
/// bounded by a wall-clock timeout without pipe-buffer deadlocks.
pub struct CancellableChild {
    child: Child,
    cancelled: Arc<AtomicBool>,
    finished: bool,
    stdout_thread: Option<thread::JoinHandle<Vec<u8>>>,
    stderr_thread: Option<thread::JoinHandle<Vec<u8>>>,
}

fn kill_process_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        let pid = child.id() as libc::pid_t;
        if pid > 0 {
            // SAFETY: child was spawned into its own process group (`pgid == pid`).
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

impl CancellableChild {
    pub fn cancel_handle(&self) -> CancelHandle {
        CancelHandle {
            cancelled: Arc::clone(&self.cancelled),
        }
    }

    pub fn wait_with_timeout(mut self, timeout: Duration) -> Result<place::Output, String> {
        let deadline = Instant::now() + timeout;
        let status = loop {
            if self.cancelled.load(Ordering::SeqCst) {
                kill_process_tree(&mut self.child);
                self.finished = true;
                return Err("command cancelled".to_string());
            }
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    self.finished = true;
                    break status;
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        kill_process_tree(&mut self.child);
                        self.finished = true;
                        return Err(format!(
                            "command timed out after {:.1}s",
                            timeout.as_secs_f64()
                        ));
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => {
                    kill_process_tree(&mut self.child);
                    self.finished = true;
                    return Err(format!("wait for pi command: {error}"));
                }
            }
        };
        let stdout = self
            .stdout_thread
            .take()
            .and_then(|t| t.join().ok())
            .unwrap_or_default();
        let stderr = self
            .stderr_thread
            .take()
            .and_then(|t| t.join().ok())
            .unwrap_or_default();
        Ok(place::Output {
            success: status.success(),
            status: status.to_string(),
            stdout,
            stderr,
        })
    }
}

impl Drop for CancellableChild {
    fn drop(&mut self) {
        if !self.finished {
            kill_process_tree(&mut self.child);
            self.finished = true;
        }
    }
}

fn drain_pipe_capped<R: Read>(pipe: Option<R>, max_bytes: usize) -> Vec<u8> {
    let Some(mut pipe) = pipe else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match pipe.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if out.len() < max_bytes {
                    let take = (max_bytes - out.len()).min(n);
                    out.extend_from_slice(&buf[..take]);
                }
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Installation {
    pub executable: PathBuf,
    pub version: Version,
    pub flavor: PiFlavor,
    pub launch: Launch,
}

impl Installation {
    pub fn is_untested(&self) -> bool {
        is_untested(self.version)
    }

    /// pi as this setup runs it: its `PATH`, agent directory and variables.
    /// Every pi the app starts for the setup goes through here.
    pub fn command(&self) -> Command {
        let mut command = command(&self.executable);
        for (name, value) in self.environment() {
            command.env(name, value);
        }
        command
    }

    /// Runs this pi with `arguments` to its end, here or on its machine.
    pub fn run(&self, arguments: &[&str], timeout: Duration) -> std::io::Result<place::Output> {
        if let Some(host) = &self.launch.host {
            return place::run(
                host,
                serde_json::json!({
                    "program": self.executable,
                    "args": arguments,
                    "env": self.variables_there(),
                    "timeout": timeout.as_millis() as u64,
                }),
            );
        }
        let output = self
            .command()
            .args(arguments)
            .stdin(Stdio::null())
            .output()?;
        Ok(place::Output {
            success: output.status.success(),
            status: output.status.to_string(),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }

    /// Spawns a local `pi` subprocess in optional `cwd` with piped stdout/stderr
    /// drained on background threads and explicit cancellation support.
    pub fn spawn_cancellable_in(
        &self,
        cwd: Option<&Path>,
        arguments: &[&str],
    ) -> Result<CancellableChild, String> {
        if self.launch.host.is_some() {
            return Err("local CLI runner is not supported on remote SSH setups".to_string());
        }
        let mut cmd = self.command();
        crate::platform::hide_console(&mut cmd);
        cmd.args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            // SAFETY: `setpgid(0, 0)` is async-signal-safe and isolates the spawned
            // subtree into its own process group so timeout/cancel kills descendants too.
            unsafe {
                cmd.pre_exec(|| {
                    let _ = libc::setpgid(0, 0);
                    Ok(())
                });
            }
        }
        let mut child = cmd
            .spawn()
            .map_err(|error| format!("spawn {}: {error}", self.executable.display()))?;
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let stdout_thread = thread::spawn(move || drain_pipe_capped(stdout_pipe, 16 * 1024 * 1024));
        let stderr_thread = thread::spawn(move || drain_pipe_capped(stderr_pipe, 4 * 1024 * 1024));
        Ok(CancellableChild {
            child,
            cancelled: Arc::new(AtomicBool::new(false)),
            finished: false,
            stdout_thread: Some(stdout_thread),
            stderr_thread: Some(stderr_thread),
        })
    }

    /// Runs a local `pi` subprocess in optional `cwd` with hard `timeout` enforcement
    /// and concurrent pipe draining so >64KB outputs never deadlock.
    pub fn run_local_in(
        &self,
        cwd: Option<&Path>,
        arguments: &[&str],
        timeout: Duration,
    ) -> Result<place::Output, String> {
        self.spawn_cancellable_in(cwd, arguments)?
            .wait_with_timeout(timeout)
    }

    /// The variables of the setup for a pi on another machine; its `PATH` is
    /// the host program's business.
    pub fn variables_there(&self) -> serde_json::Map<String, serde_json::Value> {
        let agent_dir = self.launch.agent_dir.as_ref();
        agent_dir
            .map(|directory| {
                (
                    "PI_CODING_AGENT_DIR".to_string(),
                    directory.display().to_string().into(),
                )
            })
            .into_iter()
            .chain(
                self.launch
                    .env
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone().into())),
            )
            .collect()
    }

    /// The variables `command` sets, for the places that start pi another
    /// way (the login runs in a pseudo-terminal).
    pub fn environment(&self) -> Vec<(String, OsString)> {
        let mut environment = vec![(
            "PATH".to_string(),
            path_with_executable_dir(&self.executable),
        )];
        // The variable, not `--agent-dir`: every supported pi reads it.
        if let Some(agent_dir) = &self.launch.agent_dir {
            environment.push(("PI_CODING_AGENT_DIR".to_string(), agent_dir.into()));
        }
        environment.extend(
            self.launch
                .env
                .iter()
                .map(|(name, value)| (name.clone(), OsString::from(value))),
        );
        environment
    }
}

#[derive(Clone, Debug)]
pub enum CheckError {
    NotFound,
    /// No pi on another machine.
    NotFoundThere {
        host: String,
    },
    /// No connection to the machine; it is tried again by itself.
    Unreachable {
        host: String,
        reason: String,
    },
    VersionUnreadable {
        executable: PathBuf,
        details: String,
    },
    Unsupported {
        // Boxed: an installation is large, and the error travels in a `Result`.
        installation: Box<Installation>,
    },
}

impl fmt::Display for CheckError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::NotFound => formatter.write_str(&t!("pi-not-found")),
            CheckError::NotFoundThere { host } => {
                formatter.write_str(&t!("pi-not-found-there", host = host))
            }
            CheckError::Unreachable { host, reason } => {
                formatter.write_str(&t!("machine-not-connected", host = host, reason = reason))
            }
            CheckError::VersionUnreadable {
                executable,
                details,
            } => formatter.write_str(&t!(
                "pi-version-unreadable",
                program = executable.display(),
                details = details
            )),
            CheckError::Unsupported { installation } if installation.version < MIN_PI => formatter
                .write_str(&t!(
                    "pi-too-old",
                    version = installation.version,
                    program = installation.executable.display(),
                    needed = MIN_PI
                )),
            CheckError::Unsupported { installation } => formatter.write_str(&t!(
                "pi-too-new",
                version = installation.version,
                program = installation.executable.display(),
                major = MIN_PI.major.to_string()
            )),
        }
    }
}

/// A `Command` that runs pi without opening a console window.
///
/// On Windows pi is usually the npm shim `pi.cmd`. Rust starts a batch file
/// through `cmd.exe` itself and escapes the arguments the way `cmd.exe` reads
/// them (or refuses the ones it cannot escape), so a folder called `R&D` in a
/// session path is not read as a second command. A hand-written `cmd /c`
/// would get the plain quoting, which `cmd.exe` does not follow.
fn command(executable: &Path) -> Command {
    let mut command = Command::new(executable);
    crate::platform::hide_console(&mut command);
    command
}

/// Finds pi, reads its version and checks that the app supports it.
pub fn check_installation(launch: &Launch) -> Result<Installation, CheckError> {
    check_installation_in(launch, &LookupEnv::current(), true)
}

#[derive(Clone)]
struct LookupEnv {
    path: Option<OsString>,
    shell: Option<OsString>,
    home: Option<PathBuf>,
    pi_executable: Option<OsString>,
}

impl LookupEnv {
    fn current() -> Self {
        Self {
            path: std::env::var_os("PATH"),
            shell: std::env::var_os("SHELL"),
            home: std::env::var_os("HOME").map(PathBuf::from),
            pi_executable: std::env::var_os("PI_EXECUTABLE"),
        }
    }
}

fn check_installation_in(
    launch: &Launch,
    env: &LookupEnv,
    background_warm: bool,
) -> Result<Installation, CheckError> {
    if let Some(host) = &launch.host {
        return check_installation_there(host, launch);
    }
    let executable = match &launch.executable {
        // A setup names its pi; a wrong path is its own mistake to show.
        Some(executable) if executable.is_file() => executable.clone(),
        Some(executable) => {
            return Err(CheckError::VersionUnreadable {
                executable: executable.clone(),
                details: t!("pi-no-such-file"),
            });
        }
        None => discover_in(env).ok_or(CheckError::NotFound)?,
    };
    let node_lookup = prepare_node_directory_in(&executable, env);
    let run_version = || {
        let mut version_command = command(&executable);
        run_with_timeout(
            version_command
                .arg("--version")
                .env("PATH", path_with_executable_dir_in(&executable, env.path.as_deref())),
            COMMAND_TIMEOUT,
        )
    };
    let output = match run_version() {
        Ok(output) => {
            if node_lookup == NodeLookup::DeferredInteractive && background_warm {
                let executable = executable.clone();
                let env = env.clone();
                thread::spawn(move || {
                    remember_interactive_node_directory_in(&executable, &env);
                });
            }
            output
        }
        Err(_) if node_lookup == NodeLookup::DeferredInteractive => {
            // A wrapper script may still call bare `node`; resolve the
            // interactive shell's node now and try `--version` once more.
            remember_interactive_node_directory_in(&executable, env);
            run_version().map_err(|details| CheckError::VersionUnreadable {
                executable: executable.clone(),
                details,
            })?
        }
        Err(details) => {
            return Err(CheckError::VersionUnreadable {
                executable: executable.clone(),
                details,
            });
        }
    };

    let version = Version::find_in(&output).ok_or_else(|| CheckError::VersionUnreadable {
        executable: executable.clone(),
        details: t!("pi-unexpected-output", output = output.trim()),
    })?;

    let mut help_command = command(&executable);
    let flavor = run_with_timeout(
        help_command
            .arg("--help")
            .env("PATH", path_with_executable_dir_in(&executable, env.path.as_deref())),
        COMMAND_TIMEOUT,
    )
    .map(|help| detect_flavor_from_help(&help))
    .unwrap_or(PiFlavor::Unknown);

    let installation = Installation {
        executable,
        version,
        flavor,
        launch: launch.clone(),
    };
    if supports(installation.version) {
        Ok(installation)
    } else {
        Err(CheckError::Unsupported {
            installation: Box::new(installation),
        })
    }
}

/// The same for a pi on another machine. `agent_dir` may start with `~`; the
/// result has full paths of that machine.
fn check_installation_there(host: &str, launch: &Launch) -> Result<Installation, CheckError> {
    let machine = machine::get(host);
    let unreachable = |reason: String| CheckError::Unreachable {
        host: host.to_string(),
        reason,
    };
    let find = |path: &Path| machine.request("fs.stat", serde_json::json!({ "path": path }));
    let executable = match &launch.executable {
        Some(executable) => match find(executable) {
            Ok(_) => expand_there(&machine, executable),
            Err(error) if error.is_offline() => return Err(unreachable(error.message)),
            Err(_) => {
                return Err(CheckError::VersionUnreadable {
                    executable: executable.clone(),
                    details: t!("pi-no-such-file"),
                });
            }
        },
        None => machine
            .request("which", serde_json::json!({ "name": "pi" }))
            .map_err(|error| unreachable(error.message))?["path"]
            .as_str()
            .map(PathBuf::from)
            .ok_or_else(|| CheckError::NotFoundThere {
                host: host.to_string(),
            })?,
    };
    let mut launch = launch.clone();
    launch.agent_dir = launch
        .agent_dir
        .map(|directory| expand_there(&machine, &directory));
    let mut installation = Installation {
        executable: executable.clone(),
        version: MIN_PI,
        flavor: PiFlavor::Unknown,
        launch,
    };
    let output = installation
        .run(&["--version"], COMMAND_TIMEOUT)
        .map_err(|error| unreachable(error.to_string()))?;
    let text = String::from_utf8_lossy(&output.stdout);
    installation.version =
        Version::find_in(&text).ok_or_else(|| CheckError::VersionUnreadable {
            executable,
            details: if output.success {
                t!("pi-unexpected-output", output = text.trim())
            } else {
                String::from_utf8_lossy(&output.stderr).trim().to_string()
            },
        })?;
    if let Ok(help_output) = installation.run(&["--help"], COMMAND_TIMEOUT) {
        let help_text = format!(
            "{}{}",
            String::from_utf8_lossy(&help_output.stdout),
            String::from_utf8_lossy(&help_output.stderr)
        );
        installation.flavor = detect_flavor_from_help(&help_text);
    }
    if supports(installation.version) {
        Ok(installation)
    } else {
        Err(CheckError::Unsupported {
            installation: Box::new(installation),
        })
    }
}

/// `~/x` with the home folder of the machine.
fn expand_there(machine: &machine::Machine, path: &Path) -> PathBuf {
    match (path.strip_prefix("~"), machine.home()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_path_buf(),
    }
}

/// Explicit `PI_EXECUTABLE` first, then the general lookup.
fn discover_in(env: &LookupEnv) -> Option<PathBuf> {
    if let Some(explicit) = &env.pi_executable {
        let path = PathBuf::from(explicit);
        return path.is_file().then_some(path);
    }
    find_executable_in("pi", env)
}

/// The inherited `PATH`, then the user's login shell. Apps started from Finder
/// do not inherit PATH entries added by shell rc files (nvm, fnm, volta), so
/// the shell lookup can find programs such as `pi` there. Blocking.
pub fn find_executable(name: &str) -> Option<PathBuf> {
    find_executable_in(name, &LookupEnv::current())
}

fn find_executable_in(name: &str, env: &LookupEnv) -> Option<PathBuf> {
    find_on_path_in(name, env.path.as_deref())
        .or_else(|| find_in_shell_in(name, false, env))
        .or_else(|| find_in_shell_in(name, true, env))
}

pub fn find_on_path(name: &str) -> Option<PathBuf> {
    find_on_path_in(name, std::env::var_os("PATH").as_deref())
}

fn find_on_path_in(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    let path = path?;
    let extensions = executable_extensions(name);
    std::env::split_paths(path).find_map(|directory| {
        extensions
            .iter()
            .map(|extension| directory.join(format!("{name}{extension}")))
            .find(|candidate| candidate.is_file())
    })
}

/// Windows runs programs through one of the extensions in `PATHEXT` (`pi` is
/// really `pi.cmd`); other systems have no extension to add.
#[cfg(target_os = "windows")]
fn executable_extensions(name: &str) -> Vec<String> {
    if Path::new(name).extension().is_some() {
        return vec![String::new()];
    }
    let mut extensions: Vec<String> = Vec::new();
    if let Ok(pathext) = std::env::var("PATHEXT") {
        extensions.extend(
            pathext
                .split(';')
                .filter(|extension| !extension.is_empty())
                .map(str::to_string),
        );
    }
    if extensions.is_empty() {
        extensions.extend([".COM", ".EXE", ".BAT", ".CMD"].map(str::to_string));
    }
    // npm also writes an extensionless `pi` shell script next to `pi.cmd`;
    // Windows cannot start that, so it is only the last resort.
    extensions.push(String::new());
    extensions
}

#[cfg(not(target_os = "windows"))]
fn executable_extensions(_name: &str) -> Vec<String> {
    vec![String::new()]
}

#[cfg(target_os = "windows")]
fn find_in_shell_in(_name: &str, _interactive: bool, _env: &LookupEnv) -> Option<PathBuf> {
    // There is no login shell; a windowed app inherits the user's PATH.
    None
}

#[cfg(target_os = "windows")]
fn cached_shell_path_in(_interactive: bool, _env: &LookupEnv) -> Option<OsString> {
    None
}

#[cfg(not(target_os = "windows"))]
fn find_in_shell_in(name: &str, interactive: bool, env: &LookupEnv) -> Option<PathBuf> {
    // `name` comes from our code or a plugin manifest: only plain names are looked up.
    if !name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character))
    {
        return None;
    }
    let path = shell_path_in(interactive, env)?;
    find_on_path_in(name, Some(&path))
}

#[cfg(not(target_os = "windows"))]
fn default_shell(env: &LookupEnv) -> OsString {
    env.shell.clone().unwrap_or_else(|| {
        OsString::from(if cfg!(target_os = "macos") {
            "/bin/zsh"
        } else {
            "/bin/bash"
        })
    })
}

/// Returns a shell `PATH` only if this check burst already queried it.
#[cfg(not(target_os = "windows"))]
fn cached_shell_path_in(interactive: bool, env: &LookupEnv) -> Option<OsString> {
    let shell = default_shell(env);
    let cache = SHELL_PATH_CACHE.lock().ok()?;
    cache
        .iter()
        .find(|entry| {
            entry.started.elapsed() < SHELL_PATH_CACHE_TTL
                && entry.interactive == interactive
                && entry.shell == shell
                && entry.inherited_path == env.path
        })
        .and_then(|entry| entry.value.get().cloned().flatten())
}

/// Reads `$PATH` from the user's login (`-lc`) or interactive login (`-ilc`)
/// shell, coalescing concurrent lookups within [`SHELL_PATH_CACHE_TTL`] so
/// checking `pi`, `node`, setups and plugins at startup spawns the shell at
/// most once per mode, while "Check again" still sees fresh installations.
#[cfg(not(target_os = "windows"))]
fn shell_path_in(interactive: bool, env: &LookupEnv) -> Option<OsString> {
    let shell = default_shell(env);
    let cell = {
        let mut cache = SHELL_PATH_CACHE.lock().ok()?;
        cache.retain(|entry| entry.started.elapsed() < SHELL_PATH_CACHE_TTL);
        if let Some(existing) = cache.iter().find(|entry| {
            entry.interactive == interactive
                && entry.shell == shell
                && entry.inherited_path == env.path
        }) {
            existing.value.clone()
        } else {
            let value = Arc::new(OnceLock::new());
            cache.push(CachedShellPath {
                interactive,
                shell: shell.clone(),
                inherited_path: env.path.clone(),
                started: Instant::now(),
                value: value.clone(),
            });
            value
        }
    };
    cell.get_or_init(|| query_shell_path(interactive, &shell, env.path.as_deref()))
        .clone()
}

#[cfg(not(target_os = "windows"))]
fn query_shell_path(
    interactive: bool,
    shell: &OsStr,
    inherited_path: Option<&OsStr>,
) -> Option<OsString> {
    let flag = if interactive { "-ilc" } else { "-lc" };
    // Run `/bin/sh` as an external command so non-POSIX shells (fish, nushell,
    // tcsh) serialize their exported PATH for us, and mark the line so shell
    // startup banners cannot be mistaken for it.
    let script = format!("/bin/sh -c 'printf \"\\n{SHELL_PATH_MARKER}%s\\n\" \"$PATH\"'");
    let mut cmd = Command::new(shell);
    if let Some(path) = inherited_path {
        cmd.env("PATH", path);
    }
    let output = run_with_timeout(cmd.args([flag, &script]), COMMAND_TIMEOUT).ok()?;
    output
        .lines()
        .rev()
        .find_map(|line| line.trim().strip_prefix(SHELL_PATH_MARKER))
        .filter(|path| !path.is_empty())
        .map(OsString::from)
}

#[cfg(target_os = "windows")]
fn node_executable_name() -> &'static str {
    "node.exe"
}

#[cfg(not(target_os = "windows"))]
fn node_executable_name() -> &'static str {
    "node"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NodeLookup {
    Complete,
    /// `pi` is not an `env node` script, so interactive shell lookup was
    /// skipped before `--version` and can finish asynchronously (or on retry).
    DeferredInteractive,
}

/// Whether `executable` has a `#!` line asking `env` for `node` (such as
/// `#!/usr/bin/env node`), meaning it needs `node` on `PATH` to start.
fn uses_env_node(executable: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(executable) else {
        return false;
    };
    let mut header = [0u8; 128];
    let Ok(read) = file.read(&mut header) else {
        return false;
    };
    let header = &header[..read];
    if !header.starts_with(b"#!") {
        return false;
    }
    let first_line = header
        .split(|&byte| byte == b'\n' || byte == b'\r')
        .next()
        .unwrap_or(header);
    let line = String::from_utf8_lossy(first_line);
    let shebang = line.strip_prefix("#!").unwrap_or(&line).trim();
    let mut parts = shebang.split_whitespace();
    let Some(interpreter) = parts.next() else {
        return false;
    };
    Path::new(interpreter).file_name() == Some(OsStr::new("env"))
        && parts.any(|part| !part.starts_with('-') && part == "node")
}

fn node_directory_for(
    chosen: Option<PathBuf>,
    on_path: &Option<PathBuf>,
) -> Option<NodeDirectory> {
    let node = chosen?;
    Some(NodeDirectory {
        directory: node.parent()?.to_path_buf(),
        before: on_path
            .as_ref()
            .filter(|other| !same_file(other, &node))
            .and_then(|other| other.parent().map(Path::to_path_buf)),
    })
}

fn store_node_directory(executable: &Path, node_directory: Option<NodeDirectory>) {
    if let Ok(mut remembered) = NODE_DIRECTORY.write() {
        remembered.retain(|(known, _)| known != executable);
        remembered.push((executable.to_path_buf(), node_directory));
    }
}

/// Prepares `NODE_DIRECTORY` for `executable` without spawning an interactive
/// login shell unless `executable` actually needs `env node` and the inherited
/// `PATH` does not already lead with a user-installed `node`.
fn prepare_node_directory_in(executable: &Path, env: &LookupEnv) -> NodeLookup {
    let beside_pi = executable
        .parent()
        .is_some_and(|directory| directory.join(node_executable_name()).is_file());
    if beside_pi {
        store_node_directory(executable, None);
        return NodeLookup::Complete;
    }

    let on_path = find_on_path_in("node", env.path.as_deref());
    let user_node_on_path = match (&on_path, &env.home) {
        (Some(node), Some(home)) => node.starts_with(home),
        _ => false,
    };
    if user_node_on_path {
        store_node_directory(executable, node_directory_for(on_path.clone(), &on_path));
        return NodeLookup::Complete;
    }

    if cfg!(target_os = "windows") {
        store_node_directory(executable, node_directory_for(on_path.clone(), &on_path));
        return NodeLookup::Complete;
    }

    if uses_env_node(executable) {
        remember_interactive_node_directory_in(executable, env);
        return NodeLookup::Complete;
    }

    // Native binaries and self-contained launchers (e.g. pi-rs) do not need
    // `.zshrc`'s node just to report `--version`: seed from any already-queried
    // `-lc` PATH or inherited PATH, and defer `-ilc` off the startup path.
    let preliminary = cached_shell_path_in(false, env)
        .and_then(|path| find_on_path_in("node", Some(&path)))
        .or_else(|| on_path.clone());
    store_node_directory(executable, node_directory_for(preliminary, &on_path));
    NodeLookup::DeferredInteractive
}

/// Resolves the `node` a terminal would pick (including version managers such
/// as fnm, mise or nvm configured in interactive shell rc files) and stores it
/// for [`path_with_executable_dir`]. Blocking.
fn remember_interactive_node_directory_in(executable: &Path, env: &LookupEnv) {
    let on_path = find_on_path_in("node", env.path.as_deref());
    let chosen = find_in_shell_in("node", true, env)
        .or_else(|| find_in_shell_in("node", false, env))
        .or_else(|| on_path.clone());
    store_node_directory(executable, node_directory_for(chosen, &on_path));
}

/// Whether two paths are the same file, through symlinks too.
fn same_file(left: &Path, right: &Path) -> bool {
    left == right
        || matches!(
            (left.canonicalize(), right.canonicalize()),
            (Ok(left), Ok(right)) if left == right
        )
}

/// pi is usually a `#!/usr/bin/env node` script, so the child needs `node` on
/// PATH: the executable's directory comes first (nvm puts `node` there), then
/// the inherited PATH with the remembered node's directory (see
/// `child_path`). Does not block.
pub fn path_with_executable_dir(executable: &Path) -> OsString {
    path_with_executable_dir_in(executable, std::env::var_os("PATH").as_deref())
}

fn path_with_executable_dir_in(executable: &Path, inherited: Option<&OsStr>) -> OsString {
    let node_directory = NODE_DIRECTORY.read().ok().and_then(|remembered| {
        match remembered.iter().find(|(known, _)| known == executable) {
            Some((_, node_directory)) => node_directory.clone(),
            // Another program (a plugin) gets the node of the pi checked last, as
            // before setups. The executable's own directory stays first either way.
            None => remembered
                .iter()
                .rev()
                .find_map(|(_, node_directory)| node_directory.clone()),
        }
    });
    child_path(executable, inherited, node_directory.as_ref())
}

/// The node directory moves as little as it can, so the other tools on the
/// PATH (the agent's shell commands use it too) keep their order: right
/// before the entry whose node it must beat, or at the end when it only
/// fills a gap.
fn child_path(
    executable: &Path,
    inherited: Option<&OsStr>,
    node: Option<&NodeDirectory>,
) -> OsString {
    let mut directories: Vec<PathBuf> = executable
        .parent()
        .map(|directory| vec![directory.to_path_buf()])
        .unwrap_or_default();
    let inherited = inherited.map(std::env::split_paths).into_iter().flatten();
    match node {
        Some(NodeDirectory {
            directory,
            before: Some(before),
        }) => {
            let mut placed = false;
            for entry in inherited {
                if !placed && entry == *before {
                    directories.push(directory.clone());
                    placed = true;
                }
                // Its old place further down would be a duplicate.
                if entry != *directory {
                    directories.push(entry);
                }
            }
            if !placed {
                directories.push(directory.clone());
            }
        }
        Some(NodeDirectory {
            directory,
            before: None,
        }) => {
            directories.extend(inherited);
            if !directories.contains(directory) {
                directories.push(directory.clone());
            }
        }
        None => directories.extend(inherited),
    }
    std::env::join_paths(directories).unwrap_or_default()
}

pub(crate) fn run_with_timeout(command: &mut Command, timeout: Duration) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;

    let mut stdout = child.stdout.take().ok_or("stdout is unavailable")?;
    let mut stderr = child.stderr.take().ok_or("stderr is unavailable")?;
    let (stdout_tx, stdout_rx) = std::sync::mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut text = String::new();
        let result = stdout.read_to_string(&mut text).map(|_| text);
        let _ = stdout_tx.send(result);
    });
    // Read stderr too, so a chatty child cannot block on a full pipe; its
    // last line explains failures (e.g. "env: node: No such file or directory").
    let error_reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });

    let started = Instant::now();
    // Exiting closes stdout, waking `recv_timeout` without a 20 ms polling floor.
    let stdout_result = match stdout_rx.recv_timeout(timeout) {
        Ok(result) => result,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            if let Err(error) = child.kill() {
                return Err(t!("pi-timed-out", error = error));
            }
            let _ = child.wait();
            return Err(t!("pi-no-answer", seconds = timeout.as_secs()));
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            return Err("the reader thread panicked".to_string());
        }
    };

    let mut poll = Duration::from_millis(1);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let text = stdout_result.map_err(|error| error.to_string())?;
                let error_text = error_reader.join().unwrap_or_default();
                return if status.success() {
                    Ok(text)
                } else {
                    match error_text
                        .lines()
                        .rev()
                        .map(str::trim)
                        .find(|line| !line.is_empty())
                    {
                        Some(line) => Err(line.to_string()),
                        None => Err(t!("pi-exited-with", status = status)),
                    }
                };
            }
            Ok(None) if started.elapsed() > timeout => {
                if let Err(error) = child.kill() {
                    return Err(t!("pi-timed-out", error = error));
                }
                let _ = child.wait();
                return Err(t!("pi-no-answer", seconds = timeout.as_secs()));
            }
            Ok(None) => {
                thread::sleep(poll);
                poll = (poll * 2).min(Duration::from_millis(20));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// Starts `pi --mode rpc` in `workspace`: a new session, or `session` resumed.
pub fn spawn_pi(
    installation: &Installation,
    workspace: &Path,
    session: Option<&Path>,
    extensions: &[PathBuf],
    extra_args: &[String],
) -> std::io::Result<(JsonlProcess, mpsc::Receiver<JsonlMessage>)> {
    if remote_path::host(workspace) != installation.launch.host.as_deref() {
        // A project never runs on the wrong machine, whatever went wrong.
        return Err(std::io::Error::other(t!("machine-wrong-project")));
    }
    if let Some((host, there)) = remote_path::split(workspace) {
        return Ok(spawn_pi_there(installation, host, there, session, extra_args));
    }
    let mut command = installation.command();
    command.args(["--mode", "rpc"]);
    if let Some(bridge) = bridge_extension() {
        command.arg("--extension").arg(bridge);
    }
    // Tools that plugins ship for the agent, e.g. one whose calls a plugin draws.
    for extension in extensions {
        command.arg("--extension").arg(extension);
    }
    if let Some(session) = session {
        command.arg("--session").arg(session);
    }
    command.args(extra_args);
    // The setup's own arguments last, so they can add to ours.
    command.args(&installation.launch.args);
    command.current_dir(workspace);
    JsonlProcess::spawn(&mut command)
}

/// The same on another machine. Extensions of plugins stay out: they talk to
/// a program on this computer.
fn spawn_pi_there(
    installation: &Installation,
    host: &str,
    workspace: PathBuf,
    session: Option<&Path>,
    extra_args: &[String],
) -> (JsonlProcess, mpsc::Receiver<JsonlMessage>) {
    let session = session.map(remote_path::there);
    let program = installation.executable.clone();
    let variables = installation.variables_there();
    let extra_args = extra_args.to_vec();
    let own = installation.launch.args.clone();
    let (process, receiver) = machine::get(host).start_pi(move |machine| {
        let bridge = machine.keep("pi-gpui-bridge.ts", BRIDGE_SOURCE)?;
        let mut args = vec![
            "--mode".to_string(),
            "rpc".into(),
            "--extension".into(),
            bridge,
        ];
        if let Some(session) = &session {
            args.extend(["--session".into(), session.display().to_string()]);
        }
        args.extend(extra_args.iter().cloned());
        args.extend(own.iter().cloned());
        Ok(serde_json::json!({
            "program": &program,
            "cwd": &workspace,
            "args": args,
            "session": &session,
            "env": &variables,
        }))
    });
    (JsonlProcess::elsewhere(process), receiver)
}

const BRIDGE_SOURCE: &str = include_str!("../extensions/pi-gpui-bridge.ts");

/// The app's own extension (session tree navigation, see
/// `extensions/pi-gpui-bridge.ts`). It is embedded in the binary and written
/// to the app's data directory, then loaded with `--extension` for our pi
/// processes only. `None` if it cannot be written; tree navigation is then
/// unavailable but everything else works.
pub fn bridge_extension() -> Option<&'static Path> {
    static PATH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let dir = crate::sessions::app_data_directory()?.join("extensions");
        let path = dir.join("pi-gpui-bridge.ts");
        // Left over from when the app was called Pi GPU UI.
        let _ = std::fs::remove_file(dir.join("pi-gpu-ui-bridge.ts"));
        if std::fs::read_to_string(&path).ok().as_deref() != Some(BRIDGE_SOURCE) {
            let written =
                std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, BRIDGE_SOURCE));
            if let Err(error) = written {
                eprintln!("pi-gpui: could not write the bridge extension: {error}");
                return None;
            }
        }
        Some(path)
    })
    .as_deref()
}

/// Names a session that is not open: starts pi on it just long enough to send
/// `set_session_name`, so pi itself writes the change.
pub async fn rename_session(
    installation: Installation,
    workspace: PathBuf,
    session: PathBuf,
    name: String,
) -> Result<(), String> {
    use futures::StreamExt as _;
    let (process, mut receiver) = spawn_pi(&installation, &workspace, Some(&session), &[], &[])
        .map_err(|error| error.to_string())?;
    process
        .send(serde_json::json!({ "id": "rename", "type": "set_session_name", "name": name }))?;
    let mut result = Err(t!("pi-exited-before-rename"));
    while let Some(message) = receiver.next().await {
        match message {
            JsonlMessage::Record(record)
                if record["type"] == "response" && record["id"] == "rename" =>
            {
                result = if record["success"].as_bool() == Some(true) {
                    Ok(())
                } else {
                    Err(record["error"]
                        .as_str()
                        .map_or_else(|| t!("pi-rename-failed"), str::to_string))
                };
                break;
            }
            JsonlMessage::Exited { stderr_tail, .. } => {
                if !stderr_tail.trim().is_empty() {
                    result = Err(stderr_tail.trim().to_string());
                }
                return result;
            }
            _ => {}
        }
    }
    if remote_path::is_remote(&workspace) {
        process.leave();
        return result;
    }
    // Closing stdin ends pi; wait for it so the session file is complete.
    drop(process);
    while let Some(message) = receiver.next().await {
        if matches!(message, JsonlMessage::Exited { .. }) {
            break;
        }
    }
    result
}

/// The bridge's command; hidden from the command menu.
pub const NAVIGATE_COMMAND: &str = "pi-gpui-navigate";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_the_minimum_and_newer_minors_of_the_same_major() {
        let version = |text| Version::find_in(text).expect("version");
        assert!(!supports(version("0.9.9")));
        assert!(supports(version("1.0.0")));
        assert!(supports(version("1.0.6")));
        assert!(supports(version("1.4.0")));
        assert!(supports(version("1.4.7")));
        assert!(supports(version("1.9.0")));
        assert!(!supports(version("2.0.0")));
        assert!(!is_untested(version("1.4.7")));
        assert!(supports(version("1.10.0")));
        assert!(!is_untested(version("1.10.2")));
        assert!(is_untested(version("1.11.0")));
    }

    #[test]
    fn version_is_found_inside_noise() {
        assert_eq!(
            Version::find_in("pi v1.4.0\n"),
            Some(Version {
                major: 1,
                minor: 4,
                patch: 0
            })
        );
        assert_eq!(Version::find_in("no version"), None);
    }

    fn node(directory: &str, before: Option<&str>) -> NodeDirectory {
        NodeDirectory {
            directory: PathBuf::from(directory),
            before: before.map(PathBuf::from),
        }
    }

    /// A PATH the way this system writes it, so the tests run everywhere.
    fn joined(parts: &[&str]) -> OsString {
        std::env::join_paths(parts.iter().map(Path::new)).unwrap()
    }

    #[test]
    fn node_directory_goes_before_the_node_it_must_beat() {
        // Finder's PATH has Homebrew's node; the shell picked mise's.
        let path = child_path(
            Path::new("/pi/bin/pi"),
            Some(&joined(&["/pyenv/shims", "/opt/homebrew/bin", "/usr/bin"])),
            Some(&node("/mise/node/bin", Some("/opt/homebrew/bin"))),
        );
        assert_eq!(
            path,
            joined(&[
                "/pi/bin",
                "/pyenv/shims",
                "/mise/node/bin",
                "/opt/homebrew/bin",
                "/usr/bin",
            ])
        );
    }

    #[test]
    fn node_directory_behind_another_node_moves_before_it() {
        let path = child_path(
            Path::new("/pi/bin/pi"),
            Some(&joined(&[
                "/opt/homebrew/bin",
                "/usr/local/bin",
                "/usr/bin",
            ])),
            Some(&node("/usr/local/bin", Some("/opt/homebrew/bin"))),
        );
        assert_eq!(
            path,
            joined(&["/pi/bin", "/usr/local/bin", "/opt/homebrew/bin", "/usr/bin",])
        );
    }

    #[test]
    fn node_directory_fills_a_gap_at_the_end() {
        let path = child_path(
            Path::new("/pi/bin/pi"),
            Some(&joined(&["/usr/bin", "/bin"])),
            Some(&node("/mise/node/bin", None)),
        );
        assert_eq!(
            path,
            joined(&["/pi/bin", "/usr/bin", "/bin", "/mise/node/bin"])
        );
    }

    #[test]
    fn node_directory_that_already_wins_keeps_its_place() {
        let path = child_path(
            Path::new("/pi/bin/pi"),
            Some(&joined(&["/pyenv/shims", "/usr/bin"])),
            Some(&node("/usr/bin", None)),
        );
        assert_eq!(path, joined(&["/pi/bin", "/pyenv/shims", "/usr/bin"]));
    }

    #[test]
    fn path_without_a_remembered_node_is_unchanged() {
        let path = child_path(Path::new("/pi/bin/pi"), Some(&joined(&["/usr/bin"])), None);
        assert_eq!(path, joined(&["/pi/bin", "/usr/bin"]));
    }

    #[test]
    fn the_default_setup_sets_only_path_and_a_setup_adds_its_own() {
        let installation = |launch| Installation {
            executable: PathBuf::from("/opt/pi/bin/pi"),
            version: MIN_PI,
            flavor: PiFlavor::Unknown,
            launch,
        };
        let variables = |installation: &Installation| -> Vec<OsString> {
            installation
                .command()
                .get_envs()
                .map(|(name, _)| name.to_os_string())
                .collect()
        };
        // As in 0.2.24: pi gets the app's environment with its PATH.
        let default = installation(Launch::default());
        assert_eq!(variables(&default), ["PATH"]);
        assert_eq!(default.environment().len(), 1);

        let setup = installation(Launch {
            agent_dir: Some(PathBuf::from("/home/me/.pi/work")),
            env: vec![("HTTPS_PROXY".into(), "http://proxy:3128".into())],
            args: vec!["--no-mcp".into()],
            ..Launch::default()
        });
        assert_eq!(
            setup.environment()[1..],
            [
                (
                    "PI_CODING_AGENT_DIR".to_string(),
                    "/home/me/.pi/work".into()
                ),
                ("HTTPS_PROXY".to_string(), "http://proxy:3128".into())
            ]
        );
        let mut names = variables(&setup);
        names.sort();
        assert_eq!(names, ["HTTPS_PROXY", "PATH", "PI_CODING_AGENT_DIR"]);
    }

    #[cfg(unix)]
    #[test]
    fn fast_commands_finish_without_polling_delay() {
        let started = Instant::now();
        for _ in 0..5 {
            let output =
                run_with_timeout(Command::new("/bin/echo").arg("pi 1.4.0"), Duration::from_secs(1))
                    .expect("echo succeeds");
            assert_eq!(output.trim(), "pi 1.4.0");
        }
        assert!(
            started.elapsed() < Duration::from_millis(80),
            "5 fast commands took {:?} (expected < 80ms without 20ms polling sleeps)",
            started.elapsed()
        );
    }

    #[cfg(unix)]
    struct TestDir(PathBuf);

    #[cfg(unix)]
    impl TestDir {
        fn new(label: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "pi-code-pi-test-{}-{label}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temp test dir");
            Self(path)
        }

        fn write_executable(&self, relative: &str, contents: &str) -> PathBuf {
            use std::os::unix::fs::PermissionsExt as _;
            let path = self.0.join(relative);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("create parent dir");
            }
            std::fs::write(&path, contents).expect("write script");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("chmod +x");
            path
        }

        fn make_fake_shell(&self, login_bin: &Path, interactive_bin: &Path, interactive_delay_ms: u64) -> (PathBuf, PathBuf) {
            let log = self.0.join("shell-calls.log");
            let delay_cmd = if interactive_delay_ms > 0 {
                format!("sleep {}.{:03}", interactive_delay_ms / 1000, interactive_delay_ms % 1000)
            } else {
                "true".to_string()
            };
            let script = format!(
                "#!/bin/sh\n\
                 flag=\"$1\"\n\
                 cmd=\"$2\"\n\
                 printf '%s\\n' \"$flag\" >> '{}'\n\
                 echo 'Welcome to noisy shell banner'\n\
                 if [ \"$flag\" = '-lc' ]; then\n\
                   export PATH='{}:'\"$PATH\"\n\
                 elif [ \"$flag\" = '-ilc' ]; then\n\
                   {delay_cmd}\n\
                   export PATH='{}:{}:'\"$PATH\"\n\
                 fi\n\
                 eval \"$cmd\"\n",
                log.display(),
                login_bin.display(),
                interactive_bin.display(),
                login_bin.display(),
            );
            (self.write_executable("fake-shell", &script), log)
        }
    }

    #[cfg(unix)]
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_interactive_login_shell_finds_standalone_pi_without_interactive_rc() {
        let dir = TestDir::new("non-interactive");
        let pi_path = dir.write_executable("login-bin/pi", "#!/bin/sh\necho 'pi 1.4.0'\n");
        let interactive_bin = dir.0.join("interactive-bin");
        std::fs::create_dir_all(&interactive_bin).unwrap();
        let (shell, log) = dir.make_fake_shell(pi_path.parent().unwrap(), &interactive_bin, 1500);
        let env = LookupEnv {
            path: Some(OsString::from("/usr/bin:/bin")),
            shell: Some(shell.into_os_string()),
            home: Some(dir.0.join("home")),
            pi_executable: None,
        };

        let started = Instant::now();
        let installation =
            check_installation_in(&Launch::default(), &env, false).expect("finds pi via -lc");
        let calls = std::fs::read_to_string(&log).unwrap_or_default();
        assert_eq!(calls.lines().collect::<Vec<_>>(), ["-lc"]);
        assert!(
            started.elapsed() < Duration::from_millis(1200),
            "check_installation blocked on slow -ilc shell: {:?}",
            started.elapsed()
        );
        assert_eq!(installation.executable, pi_path);
        assert_eq!(installation.version, Version::find_in("1.4.0").unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn both_pi_and_node_in_interactive_rc_query_shell_only_once() {
        let dir = TestDir::new("coalesced-ilc");
        let empty_login = dir.0.join("empty-login");
        std::fs::create_dir_all(&empty_login).unwrap();
        // Separate folders so `beside_pi` is false and both lookups need `-ilc`.
        let pi_path = dir.write_executable("interactive-pi/pi", "#!/usr/bin/env node\n");
        let node_path =
            dir.write_executable("interactive-node/node", "#!/bin/sh\necho 'pi 1.4.5'\n");
        let log = dir.0.join("shell-calls.log");
        let shell = dir.write_executable(
            "fake-shell",
            &format!(
                "#!/bin/sh\n\
                 flag=\"$1\"\n\
                 cmd=\"$2\"\n\
                 printf '%s\\n' \"$flag\" >> '{}'\n\
                 if [ \"$flag\" = '-ilc' ]; then\n\
                   export PATH='{}:{}:'\"$PATH\"\n\
                 fi\n\
                 eval \"$cmd\"\n",
                log.display(),
                pi_path.parent().unwrap().display(),
                node_path.parent().unwrap().display(),
            ),
        );
        let env = LookupEnv {
            path: Some(OsString::from("/usr/bin:/bin")),
            shell: Some(shell.into_os_string()),
            home: Some(dir.0.join("home")),
            pi_executable: None,
        };

        let installation =
            check_installation_in(&Launch::default(), &env, false).expect("finds pi and node");
        assert_eq!(installation.executable, pi_path);
        assert_eq!(installation.version, Version::find_in("1.4.5").unwrap());
        let calls = std::fs::read_to_string(&log).unwrap_or_default();
        assert_eq!(calls.lines().collect::<Vec<_>>(), ["-lc", "-ilc"]);
    }

    #[cfg(unix)]
    #[test]
    fn identifies_scripts_that_use_env_node() {
        let dir = TestDir::new("shebangs");
        let env_node = dir.write_executable("a", "#!/usr/bin/env node\nconsole.log(1)\n");
        let env_s_node =
            dir.write_executable("b", "#!/usr/bin/env -S node --no-warnings\nconsole.log(1)\n");
        let direct_node = dir.write_executable("c", "#!/opt/homebrew/bin/node\n");
        let sh_script = dir.write_executable("d", "#!/bin/sh\necho 'pi 1.4.0'\n");
        let binary = dir.write_executable("e", "\x7fELF\x02\x01\x01\x00binary");

        assert!(uses_env_node(&env_node));
        assert!(uses_env_node(&env_s_node));
        assert!(!uses_env_node(&direct_node));
        assert!(!uses_env_node(&sh_script));
        assert!(!uses_env_node(&binary));
    }

    #[cfg(unix)]
    #[test]
    fn timed_out_command_is_stopped() {
        let started = Instant::now();
        let result = run_with_timeout(
            Command::new("/bin/sleep").arg("5"),
            Duration::from_millis(100),
        );
        assert!(result.is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[test]
    fn node_script_pi_queries_interactive_shell_at_most_once() {
        let dir = TestDir::new("single-ilc");
        let login_bin = dir.0.join("login-bin");
        std::fs::create_dir_all(&login_bin).unwrap();
        // pi lives in login-bin (e.g. ~/.local/bin/pi), while node only exists in
        // interactive-bin (e.g. fnm/nvm in ~/.zshrc).
        let pi_path = dir.write_executable("login-bin/pi", "#!/usr/bin/env node\n");
        let node_path = dir.write_executable("interactive-bin/node", "#!/bin/sh\necho 'pi 1.4.2'\n");
        let (shell, log) = dir.make_fake_shell(&login_bin, node_path.parent().unwrap(), 0);
        let env = LookupEnv {
            path: Some(OsString::from("/usr/bin:/bin")),
            shell: Some(shell.into_os_string()),
            home: Some(dir.0.join("home")),
            pi_executable: None,
        };

        let installation =
            check_installation_in(&Launch::default(), &env, false).expect("finds pi and node");
        assert_eq!(installation.executable, pi_path);
        assert_eq!(installation.version, Version::find_in("1.4.2").unwrap());
        let calls = std::fs::read_to_string(&log).unwrap_or_default();
        let ilc_calls = calls.lines().filter(|&line| line == "-ilc").count();
        assert_eq!(ilc_calls, 1, "expected at most 1 -ilc call, got calls:\n{calls}");
    }

    #[cfg(unix)]
    #[test]
    fn terminal_path_with_user_node_spawns_no_login_shell() {
        let dir = TestDir::new("terminal-fast");
        let home = dir.0.join("home");
        let pi_path = dir.write_executable("bin/pi", "#!/usr/bin/env node\n");
        let node_path =
            dir.write_executable("home/.fnm/bin/node", "#!/bin/sh\necho 'pi 1.5.0'\n");
        let (shell, log) =
            dir.make_fake_shell(pi_path.parent().unwrap(), node_path.parent().unwrap(), 0);
        let inherited = std::env::join_paths([
            pi_path.parent().unwrap(),
            node_path.parent().unwrap(),
            Path::new("/usr/bin"),
            Path::new("/bin"),
        ])
        .unwrap();
        let env = LookupEnv {
            path: Some(inherited),
            shell: Some(shell.into_os_string()),
            home: Some(home),
            pi_executable: None,
        };

        let installation =
            check_installation_in(&Launch::default(), &env, false).expect("uses inherited PATH");
        assert_eq!(installation.executable, pi_path);
        assert_eq!(installation.version, Version::find_in("1.5.0").unwrap());
        assert!(
            !log.exists(),
            "expected zero shell spawns when pi and user node are already on PATH, got: {:?}",
            std::fs::read_to_string(&log)
        );
    }

    #[cfg(unix)]
    #[test]
    fn sh_wrapper_needing_interactive_node_retries_and_succeeds() {
        let dir = TestDir::new("sh-wrapper-fallback");
        let pi_path = dir.write_executable("login-bin/pi", "#!/bin/sh\nexec node --version\n");
        let node_path =
            dir.write_executable("interactive-bin/node", "#!/bin/sh\necho 'pi 1.6.0'\n");
        let (shell, _log) =
            dir.make_fake_shell(pi_path.parent().unwrap(), node_path.parent().unwrap(), 0);
        let env = LookupEnv {
            path: Some(OsString::from("/usr/bin:/bin")),
            shell: Some(shell.into_os_string()),
            home: Some(dir.0.join("home")),
            pi_executable: None,
        };

        let installation =
            check_installation_in(&Launch::default(), &env, false).expect("falls back to -ilc node");
        assert_eq!(installation.executable, pi_path);
        assert_eq!(installation.version, Version::find_in("1.6.0").unwrap());
    }

    #[test]
    fn detect_flavor_from_help_handles_npm_pi_rs_and_upstream_js() {
        let pi_rs_help = "\
Pi coding agent for the terminal\n\
\n\
Usage: pi [OPTIONS] [PROMPT]... [COMMAND]\n\
\n\
Commands:\n\
  mcp      Configure and inspect MCP servers without starting a session\n\
  plugin   Create, package, publish, install and manage native plugins\n\
  update   Update configured JavaScript extension packages\n\
\n\
Options:\n\
      --acp\n\
          Serve Agent Client Protocol stable v1 over stdin/stdout\n\
      --permission-mode <MODE>\n";
        assert_eq!(detect_flavor_from_help(pi_rs_help), PiFlavor::PiRs);

        let js_pi_help = "\
Usage: pi [options] [prompt]\n\
\n\
Options:\n\
  --mode <mode>      Output mode: text, json, rpc\n\
  --provider <name>  Provider name\n\
  --model <id>       Model ID\n\
  -V, --version      Output the version number\n\
\n\
Commands:\n\
  install <source>   Install a package\n\
  list               List installed packages\n\
  update [source]    Update pi or packages\n";
        assert_eq!(detect_flavor_from_help(js_pi_help), PiFlavor::UpstreamJs);

        assert_eq!(detect_flavor_from_help("pi 1.5.0\n"), PiFlavor::Unknown);
    }

    #[cfg(unix)]
    #[test]
    fn run_local_in_respects_cwd_drains_large_stdout_and_kills_on_timeout() {
        let dir = TestDir::new("run-local-in");
        let work_dir = dir.0.join("project-sub");
        std::fs::create_dir_all(&work_dir).unwrap();
        let script = dir.write_executable(
            "bin/fake-pi",
            "#!/bin/sh\n\
             case \"$1\" in\n\
               pwd) pwd -P ;;\n\
               big) head -c 160000 /dev/zero | tr '\\0' 'A' ;;\n\
               hang) sleep 10 ;;\n\
             esac\n",
        );
        let installation = Installation {
            executable: script,
            version: Version::find_in("1.0.0").unwrap(),
            flavor: PiFlavor::PiRs,
            launch: Launch::default(),
        };

        // 1) Respects cwd
        let out = installation
            .run_local_in(Some(&work_dir), &["pwd"], Duration::from_secs(5))
            .expect("pwd succeeds");
        assert!(out.success);
        let got_cwd = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        assert_eq!(
            std::fs::canonicalize(&got_cwd).unwrap(),
            std::fs::canonicalize(&work_dir).unwrap()
        );

        // 2) Drains >128KB stdout without pipe-buffer deadlock
        let big = installation
            .run_local_in(Some(&work_dir), &["big"], Duration::from_secs(5))
            .expect("big output succeeds");
        assert!(big.success);
        assert_eq!(big.stdout.len(), 160_000);

        // 3) Kills sleeping child promptly on timeout
        let started = Instant::now();
        let timed_out =
            installation.run_local_in(Some(&work_dir), &["hang"], Duration::from_millis(120));
        assert!(timed_out.is_err());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "timeout took too long: {:?}",
            started.elapsed()
        );

        // 4) CancellableChild::cancel aborts promptly
        let started = Instant::now();
        let child = installation
            .spawn_cancellable_in(Some(&work_dir), &["hang"])
            .expect("spawns hang");
        let handle = child.cancel_handle();
        let killer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            handle.cancel();
        });
        let cancelled = child.wait_with_timeout(Duration::from_secs(5));
        killer.join().unwrap();
        assert!(cancelled.is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[test]
    fn dropping_cancellable_child_kills_subprocess_tree() {
        let dir = TestDir::new("drop-kills");
        let script = dir.write_executable("bin/sleeper", "#!/bin/sh\nsleep 15\n");
        let installation = Installation {
            executable: script,
            version: Version::find_in("1.0.0").unwrap(),
            flavor: PiFlavor::PiRs,
            launch: Launch::default(),
        };
        let child = installation
            .spawn_cancellable_in(None, &[])
            .expect("spawns sleeper");
        let pid = child.child.id() as libc::pid_t;
        drop(child);

        // Wait briefly for OS reap after Drop kills the process group.
        let mut alive = true;
        for _ in 0..30 {
            // SAFETY: signal 0 probes process existence without sending a signal.
            let rc = unsafe { libc::kill(pid, 0) };
            if rc != 0 {
                alive = false;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            !alive,
            "dropping CancellableChild must kill its spawned subprocess (pid {pid} still alive)"
        );
    }
}
