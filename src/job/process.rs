use crate::platform::{self, WithoutConsoleWindow};
use std::io::PipeReader;
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub fn spawn_piped(
    exe: &Path,
    arguments: &[String],
    working_directory: &Path,
    runner: &str,
) -> std::io::Result<(Child, PipeReader)> {
    let (reader, writer) = std::io::pipe()?;
    let mut command = platform::executable_command(exe, runner);
    command
        .args(arguments)
        .current_dir(working_directory)
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .without_console_window();
    lead_own_process_group(&mut command);
    let child = command.spawn()?;
    Ok((child, reader))
}

pub fn start_detached(
    exe: &Path,
    arguments: &[String],
    working_directory: &Path,
    runner: &str,
) -> Result<(), String> {
    platform::executable_command(exe, runner)
        .args(arguments)
        .current_dir(working_directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|error| format!("Could not start {}: {error}", exe.display()))
}

#[cfg(unix)]
fn lead_own_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(not(unix))]
fn lead_own_process_group(_command: &mut Command) {}

#[cfg(windows)]
pub use windows::ProcessTree;

#[cfg(not(windows))]
pub use unix::ProcessTree;

#[cfg(windows)]
mod windows {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    const KILLED_EXIT_CODE: u32 = 1;

    pub struct ProcessTree {
        job: Option<JobHandle>,
    }

    struct JobHandle(HANDLE);

    unsafe impl Send for JobHandle {}

    impl ProcessTree {
        pub fn adopt(child: &Child) -> ProcessTree {
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if job.is_null() {
                return ProcessTree { job: None };
            }
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            unsafe {
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&limits).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                AssignProcessToJobObject(job, child.as_raw_handle());
            }
            ProcessTree {
                job: Some(JobHandle(job)),
            }
        }

        pub fn kill(&self) {
            if let Some(job) = &self.job {
                unsafe {
                    TerminateJobObject(job.0, KILLED_EXIT_CODE);
                }
            }
        }
    }

    impl Drop for ProcessTree {
        fn drop(&mut self) {
            if let Some(job) = &self.job {
                unsafe {
                    CloseHandle(job.0);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod unix {
    use std::process::{Child, Command};
    use std::time::Duration;

    const GRACE_PERIOD: Duration = Duration::from_secs(2);

    pub struct ProcessTree {
        group: u32,
    }

    impl ProcessTree {
        pub fn adopt(child: &Child) -> ProcessTree {
            ProcessTree { group: child.id() }
        }

        pub fn kill(&self) {
            let group = format!("-{}", self.group);
            signal("-TERM", &group);
            std::thread::spawn(move || {
                std::thread::sleep(GRACE_PERIOD);
                signal("-KILL", &group);
            });
        }
    }

    fn signal(signal: &str, group: &str) {
        let _ = Command::new("kill").args([signal, "--", group]).status();
    }
}
