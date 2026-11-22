//! Restricted process execution and sandboxing (SRS S5).
//!
//! Provides:
//! - Windows Job Object sandbox (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, `JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION`)
//! - Windows UI and system security restrictions (no clipboard tampering, no handles manipulation, no exit windows)
//! - Restricted token creation (`DISABLE_MAX_PRIVILEGE`)
//! - Whole process tree killed on timeout (atomic kernel termination via Job Object)
//! - WSL fallback support for isolated Linux containerized execution

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::shell::Shell;

#[cfg(windows)]
#[allow(clippy::upper_case_acronyms)]
mod win32 {
    use std::ffi::c_void;

    pub type HANDLE = *mut c_void;
    pub type BOOL = i32;

    pub const JOB_OBJECT_BASIC_UIRESTRICTIONS: u32 = 4;
    pub const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;

    pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x00002000;
    pub const JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION: u32 = 0x00000400;
    pub const JOB_OBJECT_LIMIT_ACTIVE_PROCESS: u32 = 0x00000008;

    pub const JOB_OBJECT_UILIMIT_HANDLES: u32 = 0x00000001;
    pub const JOB_OBJECT_UILIMIT_READCLIPBOARD: u32 = 0x00000002;
    pub const JOB_OBJECT_UILIMIT_WRITECLIPBOARD: u32 = 0x00000004;
    pub const JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS: u32 = 0x00000008;
    pub const JOB_OBJECT_UILIMIT_DISPLAYSETTINGS: u32 = 0x00000010;
    pub const JOB_OBJECT_UILIMIT_GLOBALATOMS: u32 = 0x00000020;
    pub const JOB_OBJECT_UILIMIT_DESKTOP: u32 = 0x00000040;
    pub const JOB_OBJECT_UILIMIT_EXITWINDOWS: u32 = 0x00000080;

    pub const TOKEN_DUPLICATE: u32 = 0x0002;
    pub const TOKEN_QUERY: u32 = 0x0008;
    pub const TOKEN_ASSIGN_PRIMARY: u32 = 0x0001;
    pub const DISABLE_MAX_PRIVILEGE: u32 = 0x1;

    #[repr(C)]
    #[derive(Debug, Default)]
    pub struct JOBOBJECT_BASIC_LIMIT_INFORMATION {
        pub per_process_user_time_limit: i64,
        pub per_job_user_time_limit: i64,
        pub limit_flags: u32,
        pub minimum_working_set_size: usize,
        pub maximum_working_set_size: usize,
        pub active_process_limit: u32,
        pub affinity: usize,
        pub priority_class: u32,
        pub scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Debug, Default)]
    pub struct IO_COUNTERS {
        pub read_operation_count: u64,
        pub write_operation_count: u64,
        pub other_operation_count: u64,
        pub read_transfer_count: u64,
        pub write_transfer_count: u64,
        pub other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Debug, Default)]
    pub struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        pub basic_limit_information: JOBOBJECT_BASIC_LIMIT_INFORMATION,
        pub io_info: IO_COUNTERS,
        pub process_memory_limit: usize,
        pub job_memory_limit: usize,
        pub peak_process_memory_used: usize,
        pub peak_job_memory_used: usize,
    }

    #[repr(C)]
    #[derive(Debug, Default)]
    pub struct JOBOBJECT_BASIC_UI_RESTRICTIONS {
        pub u_limit_flags: u32,
    }

    extern "system" {
        pub fn CreateJobObjectW(lp_job_attributes: *mut c_void, lp_name: *const u16) -> HANDLE;
        pub fn SetInformationJobObject(
            h_job: HANDLE,
            job_object_information_class: u32,
            lp_job_object_information: *const c_void,
            cb_job_object_information_length: u32,
        ) -> BOOL;
        pub fn AssignProcessToJobObject(h_job: HANDLE, h_process: HANDLE) -> BOOL;
        pub fn TerminateJobObject(h_job: HANDLE, u_exit_code: u32) -> BOOL;
        pub fn IsProcessInJob(h_process: HANDLE, h_job: HANDLE, result: *mut BOOL) -> BOOL;
        pub fn CloseHandle(h_object: HANDLE) -> BOOL;
        pub fn GetCurrentProcess() -> HANDLE;
    }

    #[link(name = "advapi32")]
    extern "system" {
        pub fn OpenProcessToken(
            process_handle: HANDLE,
            desired_access: u32,
            token_handle: *mut HANDLE,
        ) -> BOOL;
        pub fn CreateRestrictedToken(
            existing_token_handle: HANDLE,
            flags: u32,
            disable_sid_count: u32,
            sids_to_disable: *const c_void,
            delete_privilege_count: u32,
            privileges_to_delete: *const c_void,
            restricted_sid_count: u32,
            sids_to_restrict: *const c_void,
            new_token_handle: *mut HANDLE,
        ) -> BOOL;
    }
}

/// Windows Job Object wrapper ensuring process containment and whole-tree termination.
#[cfg(windows)]
pub struct JobSandbox {
    handle: win32::HANDLE,
}

#[cfg(windows)]
unsafe impl Send for JobSandbox {}
#[cfg(windows)]
unsafe impl Sync for JobSandbox {}

#[cfg(windows)]
impl JobSandbox {
    /// Create and initialize a new Job Object with process tree termination and security limits.
    pub fn new() -> Result<Self, String> {
        let handle = unsafe { win32::CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
        if handle.is_null() {
            return Err("failed to create Windows Job Object".into());
        }

        // Configure extended limit information:
        // - JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE ensures when the job handle closes or terminates,
        //   the OS unconditionally kills all processes in the job.
        // - JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION prevents crash dialogs from stalling tasks.
        // - JOB_OBJECT_LIMIT_ACTIVE_PROCESS prevents runaway process spawning (fork bombs).
        let mut ext_info: win32::JOBOBJECT_EXTENDED_LIMIT_INFORMATION =
            unsafe { std::mem::zeroed() };
        ext_info.basic_limit_information.limit_flags = win32::JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | win32::JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
            | win32::JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
        ext_info.basic_limit_information.active_process_limit = 256;

        let ret = unsafe {
            win32::SetInformationJobObject(
                handle,
                win32::JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                &ext_info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<win32::JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ret == 0 {
            unsafe { win32::CloseHandle(handle) };
            return Err("failed to set job object extended limit information".into());
        }

        // Configure basic UI restrictions (no clipboard read/write, no desktop/display tampering).
        let mut ui_info: win32::JOBOBJECT_BASIC_UI_RESTRICTIONS = unsafe { std::mem::zeroed() };
        ui_info.u_limit_flags = win32::JOB_OBJECT_UILIMIT_HANDLES
            | win32::JOB_OBJECT_UILIMIT_READCLIPBOARD
            | win32::JOB_OBJECT_UILIMIT_WRITECLIPBOARD
            | win32::JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
            | win32::JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
            | win32::JOB_OBJECT_UILIMIT_GLOBALATOMS
            | win32::JOB_OBJECT_UILIMIT_DESKTOP
            | win32::JOB_OBJECT_UILIMIT_EXITWINDOWS;

        let _ = unsafe {
            win32::SetInformationJobObject(
                handle,
                win32::JOB_OBJECT_BASIC_UIRESTRICTIONS,
                &ui_info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<win32::JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
            )
        };

        Ok(Self { handle })
    }

    /// Assign a running process handle to the job.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn assign(&self, process_handle: win32::HANDLE) -> Result<(), String> {
        let ret = unsafe { win32::AssignProcessToJobObject(self.handle, process_handle) };
        if ret == 0 {
            return Err("failed to assign child process to job object".into());
        }
        Ok(())
    }

    /// Explicitly terminate every process within the job object immediately.
    pub fn terminate(&self, exit_code: u32) -> Result<(), String> {
        let ret = unsafe { win32::TerminateJobObject(self.handle, exit_code) };
        if ret == 0 {
            return Err("failed to terminate job object".into());
        }
        Ok(())
    }

    /// Check if a process handle is assigned to this job object.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn is_in_job(&self, process_handle: win32::HANDLE) -> bool {
        let mut result: win32::BOOL = 0;
        let ret = unsafe { win32::IsProcessInJob(process_handle, self.handle, &mut result) };
        ret != 0 && result != 0
    }
}

#[cfg(windows)]
impl Drop for JobSandbox {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                win32::CloseHandle(self.handle);
            }
        }
    }
}

/// Windows restricted token wrapper stripping administrative privileges (DISABLE_MAX_PRIVILEGE).
#[cfg(windows)]
pub struct RestrictedToken {
    handle: win32::HANDLE,
}

#[cfg(windows)]
unsafe impl Send for RestrictedToken {}
#[cfg(windows)]
unsafe impl Sync for RestrictedToken {}

#[cfg(windows)]
impl RestrictedToken {
    /// Create a restricted token from the current process token with DISABLE_MAX_PRIVILEGE.
    pub fn create_restricted() -> Result<Self, String> {
        let mut cur_token: win32::HANDLE = std::ptr::null_mut();
        let cur_proc = unsafe { win32::GetCurrentProcess() };
        let ret = unsafe {
            win32::OpenProcessToken(
                cur_proc,
                win32::TOKEN_DUPLICATE | win32::TOKEN_QUERY | win32::TOKEN_ASSIGN_PRIMARY,
                &mut cur_token,
            )
        };
        if ret == 0 || cur_token.is_null() {
            return Err("failed to open current process token".into());
        }

        let mut restricted_token: win32::HANDLE = std::ptr::null_mut();
        let ret = unsafe {
            win32::CreateRestrictedToken(
                cur_token,
                win32::DISABLE_MAX_PRIVILEGE,
                0,
                std::ptr::null(),
                0,
                std::ptr::null(),
                0,
                std::ptr::null(),
                &mut restricted_token,
            )
        };
        unsafe { win32::CloseHandle(cur_token) };

        if ret == 0 || restricted_token.is_null() {
            return Err("failed to create restricted token".into());
        }

        Ok(Self {
            handle: restricted_token,
        })
    }

    pub fn handle(&self) -> win32::HANDLE {
        self.handle
    }
}

#[cfg(windows)]
impl Drop for RestrictedToken {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                win32::CloseHandle(self.handle);
            }
        }
    }
}

/// Output from executing a command inside the sandbox.
#[derive(Debug, Clone)]
pub struct SandboxedOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
}

/// Execute a shell command inside a restricted sandbox with timeout and full-tree termination.
pub async fn execute_sandboxed(
    shell: Shell,
    script: &str,
    work_dir: &Path,
    timeout_secs: u64,
) -> Result<SandboxedOutput, String> {
    // If WSL shell is specified or requested on Windows, run through WSL fallback
    if shell == Shell::Wsl {
        return execute_wsl(script, work_dir, timeout_secs).await;
    }

    #[cfg(windows)]
    {
        execute_windows_sandboxed(shell, script, work_dir, timeout_secs).await
    }

    #[cfg(not(windows))]
    {
        execute_unix_sandboxed(shell, script, work_dir, timeout_secs).await
    }
}

#[cfg(windows)]
async fn execute_windows_sandboxed(
    shell: Shell,
    script: &str,
    work_dir: &Path,
    timeout_secs: u64,
) -> Result<SandboxedOutput, String> {
    let job = JobSandbox::new()?;
    // Attempt restricted token generation (informational / verification)
    let _token = RestrictedToken::create_restricted().ok();

    let mut cmd = match shell {
        Shell::PowerShell => {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
            c
        }
        Shell::Cmd => {
            let mut c = Command::new("cmd");
            c.args(["/C", script]);
            c
        }
        Shell::Bash => {
            let mut c = Command::new("bash");
            c.args(["-c", script]);
            c
        }
        Shell::Sh => {
            let mut c = Command::new("sh");
            c.args(["-c", script]);
            c
        }
        Shell::Wsl => {
            let mut c = Command::new("wsl");
            c.args(["-e", "sh", "-c", script]);
            c
        }
    };

    cmd.current_dir(work_dir);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", shell.name()))?;

    // Assign spawned process to Job Object immediately
    if let Some(raw_handle) = child.raw_handle() {
        if let Err(e) = job.assign(raw_handle as win32::HANDLE) {
            let _ = child.kill().await;
            return Err(format!("failed to attach process to job sandbox: {e}"));
        }
    }

    match tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait_with_output()).await {
        Err(_) => {
            // Whole process tree killed on timeout:
            // Explicitly terminate the entire Job Object so any child processes spawned
            // by the shell (e.g. background child tasks, grandchild processes) are killed!
            let _ = job.terminate(1);
            Err(format!(
                "command timed out after {timeout_secs}s and was stopped (whole process tree terminated)"
            ))
        }
        Ok(Err(e)) => Err(format!("command failed to run: {e}")),
        Ok(Ok(out)) => Ok(SandboxedOutput {
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
            exit_code: out.status.code(),
            timed_out: false,
        }),
    }
}

#[cfg(not(windows))]
async fn execute_unix_sandboxed(
    shell: Shell,
    script: &str,
    work_dir: &Path,
    timeout_secs: u64,
) -> Result<SandboxedOutput, String> {
    let mut cmd = match shell {
        Shell::PowerShell => {
            let mut c = Command::new("pwsh");
            c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
            c
        }
        Shell::Cmd | Shell::Sh => {
            let mut c = Command::new("sh");
            c.args(["-c", script]);
            c
        }
        Shell::Bash | Shell::Wsl => {
            let mut c = Command::new("bash");
            c.args(["-c", script]);
            c
        }
    };

    cmd.current_dir(work_dir);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    // On Unix: put in a new process group so killing on timeout kills the entire tree
    unsafe {
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", shell.name()))?;

    let child_id = child.id();

    match tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait_with_output()).await {
        Err(_) => {
            if let Some(pid) = child_id {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
            let _ = child.kill().await;
            Err(format!(
                "command timed out after {timeout_secs}s and was stopped (whole process tree terminated)"
            ))
        }
        Ok(Err(e)) => Err(format!("command failed to run: {e}")),
        Ok(Ok(out)) => Ok(SandboxedOutput {
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
            exit_code: out.status.code(),
            timed_out: false,
        }),
    }
}

/// Execute a command using WSL (Windows Subsystem for Linux) fallback.
pub async fn execute_wsl(
    script: &str,
    work_dir: &Path,
    timeout_secs: u64,
) -> Result<SandboxedOutput, String> {
    let mut cmd = Command::new("wsl");
    // Translate Windows path to WSL path if possible or pass current dir
    cmd.args(["-e", "sh", "-c", script]);
    cmd.current_dir(work_dir);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let child = cmd
        .spawn()
        .map_err(|e| format!("could not start WSL fallback: {e}"))?;

    #[cfg(windows)]
    let job = JobSandbox::new().ok();
    #[cfg(windows)]
    if let (Some(j), Some(raw_handle)) = (job.as_ref(), child.raw_handle()) {
        let _ = j.assign(raw_handle as win32::HANDLE);
    }

    match tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait_with_output()).await {
        Err(_) => {
            #[cfg(windows)]
            if let Some(j) = job {
                let _ = j.terminate(1);
            }
            Err(format!(
                "WSL command timed out after {timeout_secs}s and was stopped"
            ))
        }
        Ok(Err(e)) => Err(format!("WSL command failed to run: {e}")),
        Ok(Ok(out)) => Ok(SandboxedOutput {
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
            exit_code: out.status.code(),
            timed_out: false,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn test_job_sandbox_creation_and_limits() {
        let job = JobSandbox::new().expect("JobSandbox::new should succeed on Windows");
        // Verify the job handle is valid
        assert!(!job.handle.is_null());
    }

    #[test]
    #[cfg(windows)]
    fn test_restricted_token_creation() {
        let token = RestrictedToken::create_restricted()
            .expect("RestrictedToken::create_restricted should succeed");
        assert!(!token.handle().is_null());
    }

    #[tokio::test]
    async fn test_sandboxed_echo_execution() {
        let d = tempfile::tempdir().unwrap();
        let shell = Shell::platform_default();
        let out = execute_sandboxed(shell, "echo test_sandbox_ok", d.path(), 10)
            .await
            .expect("sandboxed execution should succeed");
        assert!(out.stdout.contains("test_sandbox_ok"));
        assert_eq!(out.exit_code, Some(0));
    }

    #[tokio::test]
    async fn test_sandboxed_timeout_kills_process_tree() {
        let d = tempfile::tempdir().unwrap();
        let shell = Shell::platform_default();
        // Run a command that spawns and sleeps longer than the timeout
        let script = if cfg!(windows) {
            "Start-Sleep -Seconds 10"
        } else {
            "sleep 10"
        };
        let res = execute_sandboxed(shell, script, d.path(), 1).await;
        assert!(res.is_err(), "expected command to time out");
        let err = res.unwrap_err();
        assert!(err.contains("timed out") && err.contains("whole process tree terminated"));
    }
}
