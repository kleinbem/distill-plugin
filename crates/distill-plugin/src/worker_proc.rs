//! OS-level worker script path resolution, PID start-marker fingerprinting, and process-group reaping.

use std::path::{Path, PathBuf};
#[cfg(not(target_os = "linux"))]
use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::process::Child;
#[cfg(windows)]
use tokio::process::Command;

#[cfg(windows)]
const REAP_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(not(windows))]
const REAP_TIMEOUT: Duration = Duration::from_secs(3);

/// Resolve a configured worker script path, preferring the packaged archive layout adjacent to the
/// running `mesh-distill` executable when `configured` is relative and present there.
#[must_use]
pub fn resolve_worker_script_path(configured: &Path) -> PathBuf {
    let exe = std::env::current_exe().ok();
    resolve_worker_script_path_from(configured, exe.as_deref().and_then(Path::parent))
}

/// Resolve a configured worker script path relative to an explicit executable directory first,
/// falling back to the current working directory.
#[must_use]
pub fn resolve_worker_script_path_from(configured: &Path, exe_dir: Option<&Path>) -> PathBuf {
    if configured.is_absolute() {
        return configured.to_path_buf();
    }
    if let Some(dir) = exe_dir {
        let beside_exe = dir.join(configured);
        if beside_exe.is_file() {
            return beside_exe;
        }
    }
    if configured.is_file()
        && let Ok(abs) = std::path::absolute(configured)
    {
        return abs;
    }
    configured.to_path_buf()
}

/// Confirmed outcome of cross-process worker-group termination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminationOutcome {
    /// Verified worker process group was signalled and exited.
    Terminated,
    /// Original worker had already exited (or its PID was recycled to an unrelated process).
    AlreadyExited,
}

#[cfg(target_os = "linux")]
fn parse_linux_proc_stat_bytes(raw: &[u8]) -> Option<(u8, i32, String)> {
    let pos = raw.windows(2).rposition(|w| w == b") ")?;
    let after = &raw[pos + 2..];
    let mut fields = after
        .split(u8::is_ascii_whitespace)
        .filter(|s| !s.is_empty());
    let state = *fields.next()?.first()?;
    let _ppid = fields.next()?;
    let pgrp_bytes = fields.next()?;
    let pgrp = std::str::from_utf8(pgrp_bytes).ok()?.parse::<i32>().ok()?;
    // Field 22 (`starttime`) is index 19 after `(comm) `; we already consumed indices 0, 1, 2.
    let start_bytes = fields.nth(16)?;
    let start = std::str::from_utf8(start_bytes).ok()?.to_string();
    (!start.is_empty()).then_some((state, pgrp, start))
}

#[cfg(target_os = "linux")]
fn linux_pgid_has_non_zombie(pgid: i32) -> Option<bool> {
    let entries = std::fs::read_dir("/proc").ok()?;
    let mut inconclusive = false;
    for entry_res in entries {
        let Ok(entry) = entry_res else {
            inconclusive = true;
            continue;
        };
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let raw = match std::fs::read(entry.path().join("stat")) {
            Ok(raw) => raw,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                inconclusive = true;
                continue;
            }
        };
        let Some((state, proc_pgrp, _)) = parse_linux_proc_stat_bytes(&raw) else {
            inconclusive = true;
            continue;
        };
        if proc_pgrp == pgid && state != b'Z' && state != b'X' {
            return Some(true);
        }
    }
    if inconclusive { None } else { Some(false) }
}

#[cfg(unix)]
fn unix_pid_exists(pid: i32) -> bool {
    if pid <= 1 {
        return false;
    }
    // SAFETY: signal 0 probes existence of `pid` without delivering a signal.
    let rc = unsafe { libc::kill(pid, 0) };
    if rc != 0 {
        return std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
    }
    #[cfg(target_os = "linux")]
    if let Ok(raw) = std::fs::read(format!("/proc/{pid}/stat"))
        && let Some((state, _, _)) = parse_linux_proc_stat_bytes(&raw)
        && (state == b'Z' || state == b'X')
    {
        return false;
    }
    true
}

#[cfg(unix)]
pub(crate) fn unix_pgid_has_live_members(pgid: i32) -> bool {
    if pgid <= 1 {
        return false;
    }
    // SAFETY: signal 0 probes whether any process remains in process group `pgid`.
    let rc = unsafe { libc::kill(-pgid, 0) };
    if rc != 0 {
        return std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH);
    }
    #[cfg(target_os = "linux")]
    {
        linux_pgid_has_non_zombie(pgid).unwrap_or(true)
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// Probe an OS-specific process-start fingerprint for `pid` to prevent PID-reuse mis-targeting.
#[must_use]
pub fn probe_worker_start_marker(pid: u32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let raw = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
        let (state, _, start) = parse_linux_proc_stat_bytes(&raw)?;
        if state == b'Z' || state == b'X' {
            return None;
        }
        Some(start)
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        let out = std::process::Command::new("ps")
            .args(["-o", "lstart=", "-p", &pid.to_string()])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
    #[cfg(windows)]
    {
        match windows_process_status(pid) {
            WindowsPidStatus::Alive(t) => Some(t.to_string()),
            WindowsPidStatus::Exited | WindowsPidStatus::AccessDenied => None,
        }
    }
    #[cfg(all(not(unix), not(windows)))]
    {
        let _ = pid;
        None
    }
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowsPidStatus {
    Alive(u64),
    Exited,
    AccessDenied,
}

#[cfg(windows)]
fn windows_process_status(pid: u32) -> WindowsPidStatus {
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> usize;
        fn GetLastError() -> u32;
        fn GetExitCodeProcess(process: usize, exit_code: *mut u32) -> i32;
        fn GetProcessTimes(
            process: usize,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn CloseHandle(object: usize) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    const ERROR_ACCESS_DENIED: u32 = 5;
    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` reads kernel metadata only.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle == 0 {
        // SAFETY: `GetLastError` reads thread-local Win32 error state.
        let err = unsafe { GetLastError() };
        return if err == ERROR_ACCESS_DENIED {
            WindowsPidStatus::AccessDenied
        } else {
            WindowsPidStatus::Exited
        };
    }
    let mut exit_code = 0_u32;
    // SAFETY: `handle` is valid and `exit_code` is a valid stack local.
    let exit_ok = unsafe { GetExitCodeProcess(handle, &raw mut exit_code) };
    let mut creation = FileTime::default();
    let mut exit = FileTime::default();
    let mut kernel = FileTime::default();
    let mut user = FileTime::default();
    let ok = if exit_ok != 0 && exit_code == STILL_ACTIVE {
        // SAFETY: `handle` is a valid process handle and all four `FileTime` pointers are valid stack locals.
        unsafe {
            GetProcessTimes(
                handle,
                &raw mut creation,
                &raw mut exit,
                &raw mut kernel,
                &raw mut user,
            )
        }
    } else {
        0
    };
    // SAFETY: `handle` was returned by `OpenProcess` above and is closed once here.
    unsafe {
        let _ = CloseHandle(handle);
    }
    if ok == 0 {
        return WindowsPidStatus::Exited;
    }
    WindowsPidStatus::Alive((u64::from(creation.high) << 32) | u64::from(creation.low))
}

#[cfg(windows)]
fn windows_terminate_pid_direct(pid: u32) -> bool {
    const PROCESS_TERMINATE: u32 = 0x0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> usize;
        fn TerminateProcess(process: usize, exit_code: u32) -> i32;
        fn CloseHandle(object: usize) -> i32;
    }

    // SAFETY: `OpenProcess` with `PROCESS_TERMINATE` requests termination access only.
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
    if handle == 0 {
        return false;
    }
    // SAFETY: `handle` is a valid process handle owned exclusively by this call.
    let ok = unsafe { TerminateProcess(handle, 1) != 0 };
    // SAFETY: `handle` is closed once here.
    unsafe {
        let _ = CloseHandle(handle);
    }
    ok
}

#[cfg(windows)]
fn windows_live_descendant_pids(root_pid: u32) -> Option<Vec<u32>> {
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const INVALID_HANDLE_VALUE: usize = usize::MAX;
    const MAX_PATH: usize = 260;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; MAX_PATH],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, th32_process_id: u32) -> usize;
        fn Process32FirstW(snapshot: usize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: usize, lppe: *mut ProcessEntry32W) -> i32;
        fn CloseHandle(object: usize) -> i32;
    }

    // SAFETY: `CreateToolhelp32Snapshot` with `TH32CS_SNAPPROCESS` takes a read-only process snapshot.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == 0 || snap == INVALID_HANDLE_VALUE {
        return None;
    }
    let Ok(struct_size) = u32::try_from(std::mem::size_of::<ProcessEntry32W>()) else {
        // SAFETY: `snap` is a valid snapshot handle returned above.
        unsafe {
            let _ = CloseHandle(snap);
        }
        return None;
    };
    let mut entry = ProcessEntry32W {
        dw_size: struct_size,
        cnt_usage: 0,
        th32_process_id: 0,
        th32_default_heap_id: 0,
        th32_module_id: 0,
        cnt_threads: 0,
        th32_parent_process_id: 0,
        pc_pri_class_base: 0,
        dw_flags: 0,
        sz_exe_file: [0; MAX_PATH],
    };
    let mut edges: Vec<(u32, u32)> = Vec::new();
    // SAFETY: `snap` is valid and `entry.dw_size` is initialized to `size_of::<ProcessEntry32W>()`.
    let mut has_entry = unsafe { Process32FirstW(snap, &raw mut entry) != 0 };
    while has_entry {
        if entry.th32_process_id != entry.th32_parent_process_id {
            edges.push((entry.th32_parent_process_id, entry.th32_process_id));
        }
        // SAFETY: `snap` and `entry` remain valid for subsequent iteration.
        has_entry = unsafe { Process32NextW(snap, &raw mut entry) != 0 };
    }
    // SAFETY: `snap` is closed once here.
    unsafe {
        let _ = CloseHandle(snap);
    }

    let mut descendants = Vec::new();
    let mut queue = std::collections::VecDeque::from([root_pid]);
    let mut visited = std::collections::HashSet::from([root_pid]);
    while let Some(parent) = queue.pop_front() {
        for &(ppid, pid) in &edges {
            if ppid == parent
                && visited.insert(pid)
                && windows_process_status(pid) != WindowsPidStatus::Exited
            {
                descendants.push(pid);
                queue.push_back(pid);
            }
        }
    }
    Some(descendants)
}

#[cfg(windows)]
fn windows_live_child_pids(parent_pid: u32) -> Option<Vec<u32>> {
    windows_live_descendant_pids(parent_pid)
}

#[cfg(windows)]
fn windows_terminate_tree_direct(root_pid: u32, leader_alive: bool, descendants: &[u32]) {
    // Terminate deepest descendants first so children cannot respawn while the parent exits.
    for &pid in descendants.iter().rev() {
        let _ = windows_terminate_pid_direct(pid);
    }
    if leader_alive {
        let _ = windows_terminate_pid_direct(root_pid);
    }
}

#[cfg(windows)]
fn run_taskkill_bounded_sync(pid: u32, deadline: Instant) {
    let Ok(mut child) = std::process::Command::new("taskkill")
        .args(["/F", "/T", "/PID", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => {}
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(windows)]
async fn run_taskkill_bounded_async(pid: u32, deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return;
    }
    let Ok(mut child) = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
    else {
        return;
    };
    if tokio::time::timeout(remaining, child.wait()).await.is_err() {
        let _ = child.start_kill();
        let _ = tokio::time::timeout(Duration::from_millis(250), child.wait()).await;
    }
}

#[cfg(windows)]
fn wait_and_kill_windows_tree_sync(root_pid: u32, deadline: Instant) -> bool {
    let mut attempt: u32 = 0;
    loop {
        let leader_alive = windows_process_status(root_pid) != WindowsPidStatus::Exited;
        let children = windows_live_child_pids(root_pid);
        if !leader_alive && children.as_ref().is_some_and(Vec::is_empty) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        windows_terminate_tree_direct(root_pid, leader_alive, children.as_deref().unwrap_or(&[]));
        // Only spawn slow `taskkill.exe` as a fallback if direct Win32 termination didn't clear the tree.
        if attempt >= 3 {
            if leader_alive {
                run_taskkill_bounded_sync(root_pid, deadline);
            } else if let Some(pids) = children {
                for child_pid in pids {
                    if Instant::now() >= deadline {
                        return false;
                    }
                    run_taskkill_bounded_sync(child_pid, deadline);
                }
            }
        }
        attempt = attempt.saturating_add(1);
        if windows_process_status(root_pid) == WindowsPidStatus::Exited
            && windows_live_child_pids(root_pid)
                .as_ref()
                .is_some_and(Vec::is_empty)
        {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(windows)]
async fn wait_and_kill_windows_tree_async(root_pid: u32, deadline: Instant) -> bool {
    let mut attempt: u32 = 0;
    loop {
        let leader_alive = windows_process_status(root_pid) != WindowsPidStatus::Exited;
        let children = windows_live_child_pids(root_pid);
        if !leader_alive && children.as_ref().is_some_and(Vec::is_empty) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        windows_terminate_tree_direct(root_pid, leader_alive, children.as_deref().unwrap_or(&[]));
        if attempt >= 3 {
            if leader_alive {
                run_taskkill_bounded_async(root_pid, deadline).await;
            } else if let Some(pids) = children {
                for child_pid in pids {
                    if Instant::now() >= deadline {
                        return false;
                    }
                    run_taskkill_bounded_async(child_pid, deadline).await;
                }
            }
        }
        attempt = attempt.saturating_add(1);
        if windows_process_status(root_pid) == WindowsPidStatus::Exited
            && windows_live_child_pids(root_pid)
                .as_ref()
                .is_some_and(Vec::is_empty)
        {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Check whether a recorded `(worker_pgid, worker_start_marker)` or `(owner_pid, owner_start_marker)`
/// still corresponds to a live process or process group.
#[must_use]
pub fn is_recorded_worker_live(pgid_or_pid: Option<u32>, expected_marker: Option<&str>) -> bool {
    let Some(pid) = pgid_or_pid else {
        return false;
    };
    match (probe_worker_start_marker(pid), expected_marker) {
        (Some(actual), Some(expected)) => actual == expected,
        (Some(_), None) => true,
        (None, _) => {
            #[cfg(unix)]
            if let Ok(raw) = i32::try_from(pid)
                && raw > 1
            {
                return unix_pid_exists(raw) || unix_pgid_has_live_members(raw);
            }
            #[cfg(windows)]
            {
                windows_process_status(pid) != WindowsPidStatus::Exited
            }
            #[cfg(not(windows))]
            false
        }
    }
}

#[cfg(unix)]
fn terminate_recorded_worker_group_unix(
    pgid_or_pid: u32,
    expected_marker: Option<&str>,
) -> std::io::Result<TerminationOutcome> {
    let Ok(pgid) = i32::try_from(pgid_or_pid) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("invalid worker process group ID {pgid_or_pid}"),
        ));
    };
    if pgid <= 1 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("refusing to signal reserved PGID {pgid}"),
        ));
    }
    match (probe_worker_start_marker(pgid_or_pid), expected_marker) {
        (Some(actual), Some(expected)) if actual != expected => {
            return Ok(TerminationOutcome::AlreadyExited);
        }
        (None, Some(_)) => {
            if unix_pid_exists(pgid) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "cannot verify start marker of live leader PID {pgid}; refusing to signal unverified process group"
                    ),
                ));
            }
            if !unix_pgid_has_live_members(pgid) {
                return Ok(TerminationOutcome::AlreadyExited);
            }
        }
        (None, None) => {
            if !unix_pgid_has_live_members(pgid) {
                return Ok(TerminationOutcome::AlreadyExited);
            }
        }
        (Some(_), _) => {}
    }
    // SAFETY: `pgid` was verified against `expected_marker` (or its leader already exited while
    // POSIX reserves `pgid` for its descendants) and spawned with `process_group(0)`.
    let rc = unsafe { libc::kill(-pgid, libc::SIGKILL) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ESRCH) {
            return Ok(TerminationOutcome::AlreadyExited);
        }
        return Err(err);
    }
    let deadline = Instant::now() + REAP_TIMEOUT;
    while Instant::now() < deadline {
        if !unix_pgid_has_live_members(pgid) {
            return Ok(TerminationOutcome::Terminated);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        format!("worker process group {pgid} did not exit within {REAP_TIMEOUT:?}"),
    ))
}

#[cfg(windows)]
fn terminate_recorded_worker_group_windows(
    pgid_or_pid: u32,
    expected_marker: Option<&str>,
) -> std::io::Result<TerminationOutcome> {
    match (windows_process_status(pgid_or_pid), expected_marker) {
        (WindowsPidStatus::Alive(actual), Some(expected)) if actual.to_string() != expected => {
            return Ok(TerminationOutcome::AlreadyExited);
        }
        (WindowsPidStatus::AccessDenied, Some(_)) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "cannot verify start marker of live Windows PID {pgid_or_pid}; refusing to signal"
                ),
            ));
        }
        (WindowsPidStatus::Exited, _) => {
            if windows_live_child_pids(pgid_or_pid)
                .as_ref()
                .is_some_and(Vec::is_empty)
            {
                return Ok(TerminationOutcome::AlreadyExited);
            }
            if wait_and_kill_windows_tree_sync(pgid_or_pid, Instant::now() + REAP_TIMEOUT) {
                return Ok(TerminationOutcome::Terminated);
            }
            return Err(std::io::Error::other(format!(
                "worker PID {pgid_or_pid} exited but descendant processes did not exit within {REAP_TIMEOUT:?}"
            )));
        }
        (WindowsPidStatus::Alive(_) | WindowsPidStatus::AccessDenied, _) => {}
    }
    if wait_and_kill_windows_tree_sync(pgid_or_pid, Instant::now() + REAP_TIMEOUT) {
        return Ok(TerminationOutcome::Terminated);
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        format!("worker PID {pgid_or_pid} did not exit within {REAP_TIMEOUT:?}"),
    ))
}

/// Verify and terminate an external worker process group recorded on disk (CLI `job cancel`).
///
/// # Errors
///
/// Returns [`std::io::Error`] if identity verification fails for a still-live leader, signalling
/// fails (e.g. `EPERM`), or the group remains alive past the reap timeout so callers preserve
/// `worker_pgid` for retry rather than falsely reporting cancellation.
pub fn terminate_recorded_worker_group(
    pgid_or_pid: u32,
    expected_marker: Option<&str>,
) -> std::io::Result<TerminationOutcome> {
    #[cfg(unix)]
    {
        terminate_recorded_worker_group_unix(pgid_or_pid, expected_marker)
    }
    #[cfg(windows)]
    {
        terminate_recorded_worker_group_windows(pgid_or_pid, expected_marker)
    }
    #[cfg(all(not(unix), not(windows)))]
    {
        let _ = (pgid_or_pid, expected_marker);
        Ok(TerminationOutcome::AlreadyExited)
    }
}

#[cfg(unix)]
async fn wait_for_process_group_exit(pgid: i32, deadline: Instant) -> bool {
    loop {
        if !unix_pgid_has_live_members(pgid) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct JobObjectBasicLimitInformation {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct IoCounters {
    read_ops: u64,
    write_ops: u64,
    other_ops: u64,
    read_bytes: u64,
    write_bytes: u64,
    other_bytes: u64,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct JobObjectExtendedLimitInformation {
    basic_limit_information: JobObjectBasicLimitInformation,
    io_info: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct JobObjectBasicAccountingInformation {
    total_user_time: i64,
    total_kernel_time: i64,
    this_period_total_user_time: i64,
    this_period_total_kernel_time: i64,
    total_page_fault_count: u32,
    total_processes: u32,
    active_processes: u32,
    total_terminated_processes: u32,
}

/// OS process-tree containment handle (Windows Job Object with `KILL_ON_JOB_CLOSE`; zero-sized no-op on Unix).
#[derive(Debug)]
pub(crate) struct WorkerJobObject {
    #[cfg(windows)]
    handle: usize,
}

#[cfg(windows)]
impl Drop for WorkerJobObject {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CloseHandle(object: usize) -> i32;
        }
        if self.handle != 0 {
            // SAFETY: `self.handle` is a valid Job Object handle owned exclusively by this guard.
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

impl WorkerJobObject {
    /// Create a Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` and assign
    /// `child` to it so descendants (including orphaned grandchildren) remain tracked and killable
    /// independently of parent PIDs. Returns `None` on non-Windows platforms.
    #[cfg(windows)]
    pub(crate) fn attach_to_child(child: &Child) -> Option<Self> {
        match Self::try_attach_to_child(child) {
            Ok(job) => job,
            Err(err) => {
                tracing::warn!(
                    "failed attaching Windows Job Object to worker pid={:?}: {err}; falling back to PID-tree tracking",
                    child.id()
                );
                None
            }
        }
    }

    #[cfg(windows)]
    fn try_attach_to_child(child: &Child) -> Result<Option<Self>, std::io::Error> {
        const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
        const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateJobObjectW(
                lp_job_attributes: *const std::ffi::c_void,
                lp_name: *const u16,
            ) -> usize;
            fn SetInformationJobObject(
                h_job: usize,
                info_class: u32,
                info: *const std::ffi::c_void,
                info_len: u32,
            ) -> i32;
            fn AssignProcessToJobObject(h_job: usize, h_process: usize) -> i32;
        }

        let Some(raw_proc) = child.raw_handle() else {
            return Ok(None);
        };
        // SAFETY: creating an unnamed Job Object with null security attributes is valid.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let job = Self { handle };
        let mut info = JobObjectExtendedLimitInformation::default();
        info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let info_len = u32::try_from(std::mem::size_of::<JobObjectExtendedLimitInformation>())
            .map_err(|_| std::io::Error::other("job info struct size overflow"))?;
        // SAFETY: `job.handle` is valid and `info` is an initialized `JobObjectExtendedLimitInformation`.
        let set_ok = unsafe {
            SetInformationJobObject(
                job.handle,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&raw const info).cast::<std::ffi::c_void>(),
                info_len,
            )
        };
        if set_ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `job.handle` and `raw_proc` are valid OS handles owned by the supervisor.
        let assign_ok = unsafe { AssignProcessToJobObject(job.handle, raw_proc.addr()) };
        if assign_ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Some(job))
    }

    #[cfg(not(windows))]
    pub(crate) fn attach_to_child(_child: &Child) -> Option<Self> {
        None
    }

    /// Return `true` if any process (including orphaned grandchildren) is still alive in the Job Object.
    #[cfg(windows)]
    pub(crate) fn has_live_processes(&self) -> bool {
        const JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION_CLASS: u32 = 1;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn QueryInformationJobObject(
                h_job: usize,
                info_class: u32,
                info: *mut std::ffi::c_void,
                info_len: u32,
                ret_len: *mut u32,
            ) -> i32;
        }

        let mut info = JobObjectBasicAccountingInformation::default();
        let Ok(info_len) =
            u32::try_from(std::mem::size_of::<JobObjectBasicAccountingInformation>())
        else {
            return true;
        };
        let mut ret_len = 0_u32;
        // SAFETY: `self.handle` is a live Job Object and `info`/`ret_len` are valid stack locals.
        let ok = unsafe {
            QueryInformationJobObject(
                self.handle,
                JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION_CLASS,
                (&raw mut info).cast::<std::ffi::c_void>(),
                info_len,
                &raw mut ret_len,
            )
        };
        if ok == 0 {
            return true;
        }
        info.active_processes > 0
    }

    /// Terminate every process currently assigned to this Job Object.
    #[cfg(windows)]
    pub(crate) fn terminate(&self, exit_code: u32) -> bool {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn TerminateJobObject(h_job: usize, exit_code: u32) -> i32;
        }
        // SAFETY: `self.handle` is a live Job Object owned by this guard.
        unsafe { TerminateJobObject(self.handle, exit_code) != 0 }
    }
}

/// Reap any remaining process-group descendants after the direct worker child has already been
/// reaped (e.g., coordinator exited or crashed leaving child trainer subprocesses alive).
pub(crate) async fn reap_exited_process_group(
    pid: Option<u32>,
    job_object: Option<&WorkerJobObject>,
) -> bool {
    #[cfg(windows)]
    if let Some(job) = job_object {
        if !job.has_live_processes()
            && pid.is_none_or(|p| {
                windows_live_child_pids(p)
                    .as_ref()
                    .is_some_and(Vec::is_empty)
            })
        {
            return true;
        }
        let deadline = Instant::now() + REAP_TIMEOUT;
        let _ = job.terminate(1);
        while job.has_live_processes() {
            if Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        if let Some(raw_pid) = pid {
            return wait_and_kill_windows_tree_async(raw_pid, deadline).await;
        }
        return true;
    }
    #[cfg(not(windows))]
    let _ = job_object;
    let Some(raw_pid) = pid else {
        return true;
    };
    #[cfg(unix)]
    {
        let Some(group_id) = i32::try_from(raw_pid).ok().filter(|&p| p > 1) else {
            return true;
        };
        if !unix_pgid_has_live_members(group_id) {
            return true;
        }
        // SAFETY: `group_id` was the isolated worker's dedicated process group; its leader already
        // exited so POSIX reserves `group_id` exclusively for remaining descendants in the group.
        unsafe {
            let _ = libc::kill(-group_id, libc::SIGKILL);
        }
        wait_for_process_group_exit(group_id, Instant::now() + REAP_TIMEOUT).await
    }
    #[cfg(windows)]
    {
        if windows_live_child_pids(raw_pid)
            .as_ref()
            .is_some_and(Vec::is_empty)
        {
            return true;
        }
        wait_and_kill_windows_tree_async(raw_pid, Instant::now() + REAP_TIMEOUT).await
    }
    #[cfg(all(not(unix), not(windows)))]
    {
        let _ = raw_pid;
        true
    }
}

/// Gracefully terminate (`SIGTERM` on Unix) then force-kill a worker process group, returning
/// `true` only when both the direct child and all process-group descendants are confirmed exited.
pub(crate) async fn reap_process_group_graceful(
    pid: Option<u32>,
    child: Child,
    job_object: Option<&WorkerJobObject>,
    grace: Duration,
) -> bool {
    #[cfg(unix)]
    let mut child = child;
    #[cfg(unix)]
    if let Some(raw_pid) = pid
        && let Ok(pgid) = i32::try_from(raw_pid)
        && pgid > 1
    {
        // SAFETY: `child` was spawned with `process_group(0)`, so `-pgid` signals only the worker group.
        unsafe {
            let _ = libc::kill(-pgid, libc::SIGTERM);
        }
        let deadline = Instant::now() + grace;
        if let Ok(Ok(_)) = tokio::time::timeout(grace, child.wait()).await
            && wait_for_process_group_exit(pgid, deadline).await
        {
            return true;
        }
    }
    #[cfg(not(unix))]
    let _ = grace;
    reap_process_group(pid, child, job_object).await
}

/// Force-kill and reap a worker process group, returning `true` only when termination of both the
/// direct child and any process-group descendants is confirmed within `REAP_TIMEOUT`.
pub(crate) async fn reap_process_group(
    pid: Option<u32>,
    mut child: Child,
    job_object: Option<&WorkerJobObject>,
) -> bool {
    let deadline = Instant::now() + REAP_TIMEOUT;
    #[cfg(windows)]
    if let Some(job) = job_object {
        let _ = job.terminate(1);
    } else if let Some(raw_pid) = pid
        && windows_process_status(raw_pid) != WindowsPidStatus::Exited
    {
        run_taskkill_bounded_async(raw_pid, deadline).await;
    }
    #[cfg(not(windows))]
    let _ = job_object;
    #[cfg(all(not(unix), not(windows)))]
    let _ = pid;
    #[cfg(unix)]
    let pgid_opt = pid
        .and_then(|raw| i32::try_from(raw).ok())
        .filter(|&p| p > 1);
    #[cfg(unix)]
    if let Some(pgid) = pgid_opt {
        // SAFETY: `child` was spawned with `process_group(0)`, so `pgid == raw_pid` names the
        // isolated worker's dedicated process group; sending SIGKILL to `-pgid` terminates both
        // the Python coordinator and any CUDA child workers without signalling our own group.
        unsafe {
            let _ = libc::kill(-pgid, libc::SIGKILL);
        }
    }
    let _ = child.start_kill();
    let child_reaped = matches!(
        tokio::time::timeout(
            deadline.saturating_duration_since(Instant::now()),
            child.wait()
        )
        .await,
        Ok(Ok(_))
    );
    drop(child);
    if !child_reaped {
        return false;
    }
    #[cfg(unix)]
    if let Some(pgid) = pgid_opt {
        return wait_for_process_group_exit(pgid, deadline).await;
    }
    #[cfg(windows)]
    {
        if let Some(job) = job_object {
            while job.has_live_processes() {
                if Instant::now() >= deadline {
                    return false;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
        if let Some(raw_pid) = pid {
            return wait_and_kill_windows_tree_async(raw_pid, deadline).await;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn parse_linux_proc_stat_handles_non_utf8_comm_and_zombies() {
        let mut raw = b"12345 (bad-\xff-name (1)) Z 1 12345 12345 0 -1 4194304 0 0 0 0 0 0 0 0 20 0 1 0 987654 0 0\n".to_vec();
        let (state, pgrp, start) = parse_linux_proc_stat_bytes(&raw).expect("parse stat");
        assert_eq!(state, b'Z');
        assert_eq!(pgrp, 12345);
        assert_eq!(start, "987654");

        // Replace Z with S (sleeping)
        let z_pos = raw.iter().position(|&b| b == b'Z').expect("Z");
        raw[z_pos] = b'S';
        let (state2, pgrp2, start2) = parse_linux_proc_stat_bytes(&raw).expect("parse stat S");
        assert_eq!(state2, b'S');
        assert_eq!(pgrp2, 12345);
        assert_eq!(start2, "987654");
    }

    #[test]
    fn is_recorded_worker_live_recognizes_current_process_and_rejects_mismatched_marker() {
        let my_pid = std::process::id();
        let marker = probe_worker_start_marker(my_pid);
        assert!(is_recorded_worker_live(Some(my_pid), marker.as_deref()));
        if marker.is_some() {
            assert!(!is_recorded_worker_live(Some(my_pid), Some("wrong-marker")));
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn windows_job_object_tracks_and_kills_orphaned_grandchild() {
        use tokio::io::AsyncWriteExt as _;

        let dir = tempfile::tempdir().expect("tempdir");
        let ready_file = dir.path().join("grandchild_ready.txt");
        let grand_py = dir.path().join("grand.py");
        let child_py = dir.path().join("child.py");
        let parent_py = dir.path().join("parent.py");
        std::fs::write(
            &grand_py,
            "import os, pathlib, time\npathlib.Path(os.environ['READY_FILE']).write_text('ok')\ntime.sleep(60)\n",
        )
        .expect("write grand.py");
        std::fs::write(
            &child_py,
            "import subprocess, sys\nsubprocess.Popen([sys.executable, sys.argv[1]])\n",
        )
        .expect("write child.py");
        std::fs::write(
            &parent_py,
            "import subprocess, sys\nsys.stdin.readline()\nsubprocess.run([sys.executable, sys.argv[1], sys.argv[2]], check=True)\n",
        )
        .expect("write parent.py");

        let mut child = Command::new("python")
            .arg(&parent_py)
            .arg(&child_py)
            .arg(&grand_py)
            .env("READY_FILE", &ready_file)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn coordinator");
        let pid = child.id();
        let job = WorkerJobObject::attach_to_child(&child).expect("windows job object");
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(b"go\n").await.expect("signal coordinator");
            stdin.flush().await.expect("flush stdin");
        }
        let status = child.wait().await.expect("wait coordinator");
        assert!(status.success(), "coordinator exited with {status}");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready_file.is_file() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(ready_file.is_file(), "grandchild should have started");
        assert!(
            job.has_live_processes(),
            "job object must detect live grandchild after parent and child exited"
        );
        assert!(reap_exited_process_group(pid, Some(&job)).await);
        assert!(
            !job.has_live_processes(),
            "job object must have zero active processes after reap"
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn windows_fallback_reap_kills_orphaned_child_after_parent_exits() {
        use tokio::io::AsyncWriteExt as _;

        let dir = tempfile::tempdir().expect("tempdir");
        let ready_file = dir.path().join("child_ready.txt");
        let child_py = dir.path().join("child.py");
        let parent_py = dir.path().join("parent.py");
        std::fs::write(
            &child_py,
            "import os, pathlib, time\npathlib.Path(os.environ['READY_FILE']).write_text('ok')\ntime.sleep(60)\n",
        )
        .expect("write child.py");
        std::fs::write(
            &parent_py,
            "import subprocess, sys\nsys.stdin.readline()\nsubprocess.Popen([sys.executable, sys.argv[1]])\n",
        )
        .expect("write parent.py");

        let mut parent = Command::new("python")
            .arg(&parent_py)
            .arg(&child_py)
            .env("READY_FILE", &ready_file)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn parent");
        let pid = parent.id();
        if let Some(mut stdin) = parent.stdin.take() {
            stdin.write_all(b"go\n").await.expect("signal parent");
            stdin.flush().await.expect("flush stdin");
        }
        let status = parent.wait().await.expect("wait parent");
        assert!(status.success(), "parent exited with {status}");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready_file.is_file() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(ready_file.is_file(), "child should have started");
        assert!(
            reap_exited_process_group(pid, None).await,
            "fallback reap without job object must terminate orphaned child of exited parent"
        );
        let raw_pid = pid.expect("parent pid");
        assert!(
            windows_live_child_pids(raw_pid)
                .as_ref()
                .is_some_and(Vec::is_empty),
            "orphaned child must be gone after fallback reap"
        );
    }
}
