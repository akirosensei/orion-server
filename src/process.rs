//! Background Paper process supervision and local console control.
//!
//! The CLI launches a detached copy of itself as a supervisor. The supervisor
//! owns the Paper child process and exposes a small Unix-domain-socket protocol
//! to later Orion CLI invocations.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

use crate::{
    cli::SupervisorArgs,
    java,
    storage::{self, InstanceMetadata, OrionPaths},
};

#[cfg(unix)]
use std::os::unix::{
    net::{UnixListener, UnixStream},
    process::CommandExt,
};

const STOP_TIMEOUT: Duration = Duration::from_secs(60);
const START_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RuntimeStatus {
    schema_version: u32,
    state: String,
    supervisor_pid: u32,
    server_pid: Option<u32>,
    started_at_unix: Option<u64>,
    exit_code: Option<i32>,
    message: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ControlRequest {
    action: String,
    command: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ControlResponse {
    ok: bool,
    state: String,
    message: String,
    server_pid: Option<u32>,
}

#[cfg(unix)]
pub fn start(paths: &OrionPaths, name: &str) -> Result<()> {
    let metadata = storage::load_instance(paths, name)?;
    let instance_dir = paths.instances_dir.join(name);
    validate_startable(&instance_dir, &metadata)?;
    let java_path = match java::resolve(&paths.java_dir, metadata.java_major)? {
        java::JavaSelection::Managed(runtime) => runtime.java_path,
        java::JavaSelection::System(runtime) => runtime.path,
    };
    let socket = socket_path(&instance_dir);
    if socket.exists() {
        if let Ok(response) = request(&socket, "status", None)
            && (response.state == "running"
                || response.state == "starting"
                || response.state == "stopping")
        {
            bail!(
                "server '{name}' is already {} (PID {:?})",
                response.state,
                response.server_pid
            );
        }
        let _ = fs::remove_file(&socket);
    }

    let executable = std::env::current_exe().context("could not locate the Orion executable")?;
    let mut command = Command::new(executable);
    command
        .arg("__supervisor")
        .arg("--instance-dir")
        .arg(&instance_dir)
        .arg("--java-path")
        .arg(&java_path)
        .arg("--min-memory")
        .arg(&metadata.min_memory)
        .arg("--max-memory")
        .arg(&metadata.max_memory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Give the supervisor its own process group so closing the invoking terminal
    // does not send it the terminal's foreground-group hangup signal.
    unsafe {
        command.pre_exec(|| {
            if libc_setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
        .spawn()
        .context("failed to launch Orion background supervisor")?;

    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if let Ok(response) = request(&socket, "status", None) {
            if response.state == "running" {
                println!("Started server '{name}' in the background.");
                println!("Server PID: {}", response.server_pid.unwrap_or_default());
                println!("Console log: {}", console_log_path(&instance_dir).display());
                return Ok(());
            }
            if response.state == "failed" {
                bail!(
                    "server '{name}' failed during startup: {}",
                    response.message
                );
            }
        }
        thread::sleep(Duration::from_millis(150));
    }
    bail!(
        "background supervisor did not become ready within {} seconds; inspect {}",
        START_TIMEOUT.as_secs(),
        console_log_path(&instance_dir).display()
    )
}

#[cfg(not(unix))]
pub fn start(_paths: &OrionPaths, _name: &str) -> Result<()> {
    bail!("background process supervision currently supports Linux/Unix only")
}

pub fn stop(paths: &OrionPaths, name: &str) -> Result<()> {
    let instance_dir = instance_dir(paths, name)?;
    #[cfg(unix)]
    {
        let socket = socket_path(&instance_dir);
        let response = request(&socket, "stop", None).context(format!(
            "server '{name}' is not running or its supervisor is unavailable"
        ))?;
        println!("{}", response.message);
        let deadline = Instant::now() + STOP_TIMEOUT + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(status) = query_status(&instance_dir) {
                if status.state != "running"
                    && status.state != "stopping"
                    && status.state != "starting"
                {
                    println!("Server '{name}' is {}.", status.state);
                    return Ok(());
                }
            } else {
                println!("Server '{name}' has stopped.");
                return Ok(());
            }
            thread::sleep(Duration::from_millis(300));
        }
        bail!("timed out waiting for server '{name}' to stop")
    }
    #[cfg(not(unix))]
    {
        let _ = instance_dir;
        bail!("process control currently supports Linux/Unix only")
    }
}

pub fn restart(paths: &OrionPaths, name: &str) -> Result<()> {
    let dir = instance_dir(paths, name)?;
    #[cfg(unix)]
    {
        if query_status(&dir)
            .map(|s| s.state == "running" || s.state == "stopping")
            .unwrap_or(false)
        {
            stop(paths, name)?;
        }
        start(paths, name)
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        bail!("process control currently supports Linux/Unix only")
    }
}

pub fn print_status(paths: &OrionPaths, name: &str) -> Result<()> {
    let dir = instance_dir(paths, name)?;
    match query_status(&dir) {
        Ok(status) => {
            println!("Server: {name}");
            println!("State: {}", status.state);
            if let Some(pid) = status.server_pid {
                println!("PID: {pid}");
            }
            if let Some(code) = status.exit_code {
                println!("Exit code: {code}");
            }
            if let Some(message) = status.message {
                println!("Details: {message}");
            }
        }
        Err(_) => {
            println!("Server: {name}");
            println!("State: stopped");
        }
    }
    Ok(())
}

pub fn send_command(paths: &OrionPaths, name: &str, command: &str) -> Result<()> {
    if command.trim().is_empty() {
        bail!("console command cannot be empty");
    }
    let dir = instance_dir(paths, name)?;
    #[cfg(unix)]
    {
        let response = request(&socket_path(&dir), "command", Some(command.trim()))?;
        if !response.ok {
            bail!("{}", response.message);
        }
        println!("{}", response.message);
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        bail!("console communication currently supports Linux/Unix only")
    }
}

pub fn show_logs(paths: &OrionPaths, name: &str, follow: bool) -> Result<()> {
    let dir = instance_dir(paths, name)?;
    let path = console_log_path(&dir);
    if !path.exists() {
        bail!("no Orion console log exists for '{name}' yet");
    }
    let mut file =
        File::open(&path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut contents = String::new();
    file.read_to_string(&mut contents)?;
    let lines: Vec<&str> = contents.lines().collect();
    let start = lines.len().saturating_sub(60);
    for line in &lines[start..] {
        println!("{line}");
    }
    if follow {
        file.seek(SeekFrom::End(0))?;
        let mut reader = BufReader::new(file);
        loop {
            let mut line = String::new();
            let count = reader.read_line(&mut line)?;
            if count == 0 {
                thread::sleep(Duration::from_millis(250));
            } else {
                print!("{line}");
                std::io::stdout().flush()?;
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
pub fn supervise(args: SupervisorArgs) -> Result<()> {
    let instance_dir =
        fs::canonicalize(&args.instance_dir).context("could not resolve instance directory")?;
    let runtime_dir = instance_dir.join("runtime");
    let logs_dir = instance_dir.join("logs");
    fs::create_dir_all(&runtime_dir)?;
    fs::create_dir_all(&logs_dir)?;
    let socket = socket_path(&instance_dir);
    if socket.exists() {
        fs::remove_file(&socket).context("could not remove stale control socket")?;
    }
    let listener = UnixListener::bind(&socket).context("failed to create server control socket")?;
    listener.set_nonblocking(true)?;

    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(console_log_path(&instance_dir))
        .context("failed to open server console log")?;
    writeln!(log, "\n[Orion] Supervisor starting at {}", now_unix())?;
    log.flush()?;

    let server_jar = instance_dir.join("server.jar");
    if !server_jar.is_file() {
        bail!("server.jar is missing from {}", instance_dir.display());
    }
    let mut child = Command::new(&args.java_path)
        .arg(format!("-Xms{}", args.min_memory))
        .arg(format!("-Xmx{}", args.max_memory))
        .arg("-jar")
        .arg("server.jar")
        .arg("nogui")
        .current_dir(&instance_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| {
            format!(
                "failed to launch Java executable {}",
                args.java_path.display()
            )
        })?;
    let server_pid = child.id();
    let stdin = Arc::new(Mutex::new(
        child
            .stdin
            .take()
            .context("failed to capture Paper stdin")?,
    ));
    let shared_log = Arc::new(Mutex::new(log));
    if let Some(stdout) = child.stdout.take() {
        spawn_log_reader(stdout, Arc::clone(&shared_log));
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_log_reader(stderr, Arc::clone(&shared_log));
    }

    let mut status = RuntimeStatus {
        schema_version: 1,
        state: "running".into(),
        supervisor_pid: std::process::id(),
        server_pid: Some(server_pid),
        started_at_unix: Some(now_unix()),
        exit_code: None,
        message: None,
    };
    write_runtime_status(&runtime_dir, &status)?;
    fs::write(
        runtime_dir.join("supervisor.pid"),
        status.supervisor_pid.to_string(),
    )?;
    fs::write(runtime_dir.join("server.pid"), server_pid.to_string())?;

    let mut stop_requested: Option<Instant> = None;
    let mut fatal_error: Option<String> = None;
    loop {
        match child.try_wait() {
            Ok(Some(exit)) => {
                status.exit_code = exit.code();
                status.state = if exit.success() { "stopped" } else { "failed" }.into();
                status.message = Some(if exit.success() {
                    "Paper process exited normally".into()
                } else {
                    format!("Paper process exited with {exit}")
                });
                break;
            }
            Ok(None) => {}
            Err(error) => {
                fatal_error = Some(format!("failed to inspect Paper process: {error}"));
                break;
            }
        }
        if stop_requested.is_some_and(|started| started.elapsed() > STOP_TIMEOUT) {
            let _ = child.kill();
            let exit = child.wait().ok();
            status.exit_code = exit.and_then(|value| value.code());
            status.state = "stopped".into();
            status.message = Some(
                "Paper did not stop gracefully; Orion terminated the process after the timeout"
                    .into(),
            );
            break;
        }

        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut input = String::new();
                let response = match BufReader::new(&stream).read_line(&mut input) {
                    Ok(_) => {
                        match serde_json::from_str::<ControlRequest>(&input) {
                            Ok(request) => {
                                match request.action.as_str() {
                                    "status" => ControlResponse {
                                        ok: true,
                                        state: status.state.clone(),
                                        message: "Server process status retrieved".into(),
                                        server_pid: status.server_pid,
                                    },
                                    "command" => {
                                        let text = request.command.unwrap_or_default();
                                        if text.trim().is_empty()
                                            || text.contains('\n')
                                            || text.contains('\r')
                                        {
                                            ControlResponse { ok: false, state: status.state.clone(), message: "Console command must be a single non-empty line".into(), server_pid: status.server_pid }
                                        } else if let Ok(mut writer) = stdin.lock() {
                                            match writeln!(writer, "{text}")
                                                .and_then(|_| writer.flush())
                                            {
                                                Ok(()) => ControlResponse {
                                                    ok: true,
                                                    state: status.state.clone(),
                                                    message: "Command sent to Paper console".into(),
                                                    server_pid: status.server_pid,
                                                },
                                                Err(error) => ControlResponse {
                                                    ok: false,
                                                    state: status.state.clone(),
                                                    message: format!(
                                                        "failed to write to Paper console: {error}"
                                                    ),
                                                    server_pid: status.server_pid,
                                                },
                                            }
                                        } else {
                                            ControlResponse {
                                                ok: false,
                                                state: status.state.clone(),
                                                message: "Paper console is unavailable".into(),
                                                server_pid: status.server_pid,
                                            }
                                        }
                                    }
                                    "stop" => {
                                        if stop_requested.is_none() {
                                            stop_requested = Some(Instant::now());
                                            status.state = "stopping".into();
                                            let _ = write_runtime_status(&runtime_dir, &status);
                                            if let Ok(mut writer) = stdin.lock() {
                                                let _ = writeln!(writer, "stop");
                                                let _ = writer.flush();
                                            }
                                        }
                                        ControlResponse {
                                            ok: true,
                                            state: status.state.clone(),
                                            message: "Graceful shutdown requested".into(),
                                            server_pid: status.server_pid,
                                        }
                                    }
                                    _ => ControlResponse {
                                        ok: false,
                                        state: status.state.clone(),
                                        message: "Unknown supervisor action".into(),
                                        server_pid: status.server_pid,
                                    },
                                }
                            }
                            Err(error) => ControlResponse {
                                ok: false,
                                state: status.state.clone(),
                                message: format!("invalid control request: {error}"),
                                server_pid: status.server_pid,
                            },
                        }
                    }
                    Err(error) => ControlResponse {
                        ok: false,
                        state: status.state.clone(),
                        message: format!("could not read control request: {error}"),
                        server_pid: status.server_pid,
                    },
                };
                let _ = serde_json::to_writer(&mut stream, &response);
                let _ = stream.write_all(b"\n");
                let _ = stream.flush();
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(error) => {
                fatal_error = Some(format!("control socket error: {error}"));
                break;
            }
        }
        thread::sleep(Duration::from_millis(200));
    }

    if let Some(error) = fatal_error {
        let _ = child.kill();
        let _ = child.wait();
        status.state = "failed".into();
        status.message = Some(error);
    }
    status.server_pid = None;
    let _ = write_runtime_status(&runtime_dir, &status);
    let _ = fs::remove_file(runtime_dir.join("server.pid"));
    let _ = fs::remove_file(runtime_dir.join("supervisor.pid"));
    let _ = fs::remove_file(&socket);
    Ok(())
}

#[cfg(not(unix))]
pub fn supervise(_args: SupervisorArgs) -> Result<()> {
    bail!("background process supervision currently supports Linux/Unix only")
}

fn spawn_log_reader<R: Read + Send + 'static>(reader: R, log: Arc<Mutex<File>>) {
    thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut buffer = Vec::new();
        loop {
            buffer.clear();
            match reader.read_until(b'\n', &mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if let Ok(mut file) = log.lock() {
                        let _ = file.write_all(&buffer);
                        let _ = file.flush();
                    }
                }
            }
        }
    });
}

#[cfg(unix)]
fn request(socket: &Path, action: &str, command: Option<&str>) -> Result<ControlResponse> {
    let mut stream = UnixStream::connect(socket).with_context(|| {
        format!(
            "could not connect to Orion supervisor at {}",
            socket.display()
        )
    })?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let request = ControlRequest {
        action: action.into(),
        command: command.map(str::to_owned),
    };
    serde_json::to_writer(&mut stream, &request)?;
    stream.write_all(b"\n")?;
    stream.flush()?;
    let mut response = String::new();
    BufReader::new(stream)
        .read_line(&mut response)
        .context("failed to read supervisor response")?;
    serde_json::from_str(&response).context("supervisor returned an invalid response")
}

fn query_status(instance_dir: &Path) -> Result<RuntimeStatus> {
    #[cfg(unix)]
    {
        if let Ok(response) = request(&socket_path(instance_dir), "status", None) {
            return Ok(RuntimeStatus {
                schema_version: 1,
                state: response.state,
                supervisor_pid: 0,
                server_pid: response.server_pid,
                started_at_unix: None,
                exit_code: None,
                message: Some(response.message),
            });
        }
    }
    let path = runtime_dir(instance_dir).join("status.json");
    let status: RuntimeStatus =
        serde_json::from_slice(&fs::read(&path).context("runtime status is unavailable")?)?;
    if (status.state == "running" || status.state == "starting" || status.state == "stopping")
        && !supervisor_identity_alive(status.supervisor_pid, instance_dir)
    {
        return Ok(RuntimeStatus {
            state: "failed".into(),
            message: Some("stale runtime state: supervisor is no longer running".into()),
            ..status
        });
    }
    Ok(status)
}

#[cfg(target_os = "linux")]
fn supervisor_identity_alive(pid: u32, instance_dir: &Path) -> bool {
    let command_line = fs::read(format!("/proc/{pid}/cmdline"));
    if let Ok(bytes) = command_line {
        let text = String::from_utf8_lossy(&bytes);
        let expected_instance = instance_dir.to_string_lossy();
        text.contains("__supervisor") && text.contains(expected_instance.as_ref())
    } else {
        false
    }
}

#[cfg(not(target_os = "linux"))]
fn supervisor_identity_alive(_pid: u32, _instance_dir: &Path) -> bool {
    false
}

fn validate_startable(instance_dir: &Path, metadata: &InstanceMetadata) -> Result<()> {
    let jar = instance_dir.join("server.jar");
    if !jar.is_file() {
        bail!(
            "Paper server.jar is missing for '{}'; install Paper first with 'orion paper download {} --instance {}'",
            metadata.name,
            metadata.paper_version,
            metadata.name
        );
    }
    let length = fs::metadata(&jar)?.len();
    if length == 0 {
        bail!(
            "server.jar is empty for '{}'; download Paper again",
            metadata.name
        );
    }
    Ok(())
}

fn instance_dir(paths: &OrionPaths, name: &str) -> Result<PathBuf> {
    storage::load_instance(paths, name)?;
    Ok(paths.instances_dir.join(name))
}
fn runtime_dir(instance_dir: &Path) -> PathBuf {
    instance_dir.join("runtime")
}
fn socket_path(instance_dir: &Path) -> PathBuf {
    runtime_dir(instance_dir).join("control.sock")
}
fn console_log_path(instance_dir: &Path) -> PathBuf {
    instance_dir.join("logs").join("console.log")
}
fn write_runtime_status(runtime_dir: &Path, status: &RuntimeStatus) -> Result<()> {
    let temp = runtime_dir.join(format!(".status-{}.tmp", Uuid::new_v4()));
    fs::write(&temp, serde_json::to_vec_pretty(status)?)?;
    fs::rename(&temp, runtime_dir.join("status.json"))?;
    Ok(())
}
fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// libc is not a Cargo dependency: invoke setsid through a tiny FFI declaration.
#[cfg(unix)]
unsafe fn libc_setsid() -> i32 {
    unsafe extern "C" {
        fn setsid() -> i32;
    }
    // SAFETY: setsid has no pointer arguments and is called once in the child pre-exec hook.
    unsafe { setsid() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_paths_are_inside_instance() {
        let instance = Path::new("/tmp/orion/instances/survival-01");
        assert!(socket_path(instance).starts_with(instance));
        assert!(console_log_path(instance).starts_with(instance));
    }

    #[test]
    fn status_round_trips_as_json() {
        let status = RuntimeStatus {
            schema_version: 1,
            state: "running".into(),
            supervisor_pid: 42,
            server_pid: Some(43),
            started_at_unix: Some(100),
            exit_code: None,
            message: None,
        };
        let encoded = serde_json::to_vec(&status).unwrap();
        let decoded: RuntimeStatus = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded.state, "running");
        assert_eq!(decoded.server_pid, Some(43));
    }
}
