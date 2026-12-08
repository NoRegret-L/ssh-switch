use crate::state::{Action, State};
use std::{
    ffi::OsStr,
    io,
    os::windows::ffi::OsStrExt,
    ptr::null,
    thread,
    time::{Duration, Instant},
};
use windows_service::{
    service::{Service, ServiceAccess, ServiceStartType, ServiceState},
    service_manager::{ServiceManager, ServiceManagerAccess},
    Error,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::{
        Services::{
            ChangeServiceConfigW, SERVICE_AUTO_START, SERVICE_DEMAND_START, SERVICE_NO_CHANGE,
        },
        Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
    },
    UI::{
        Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
        WindowsAndMessaging::SW_HIDE,
    },
};

const SERVICE_NAME: &str = "sshd";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub state: State,
    pub startup: String,
    pub disabled: bool,
    pub detail: String,
}

fn open(access: ServiceAccess) -> windows_service::Result<Service> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;
    manager.open_service(SERVICE_NAME, access)
}

fn error_code(error: &Error) -> Option<i32> {
    match error {
        Error::Winapi(error) => error.raw_os_error(),
        _ => None,
    }
}

pub fn snapshot() -> Snapshot {
    let state = match open(ServiceAccess::QUERY_STATUS).and_then(|s| s.query_status()) {
        Ok(status) => match status.current_state {
            ServiceState::Stopped => State::Stopped,
            ServiceState::StartPending => State::Starting,
            ServiceState::Running => State::Running,
            ServiceState::StopPending => State::Stopping,
            _ => State::Other,
        },
        Err(err) => {
            return Snapshot {
                state: if error_code(&err) == Some(1060) {
                    State::Missing
                } else {
                    State::Unknown
                },
                startup: "Unknown".into(),
                disabled: false,
                detail: err.to_string(),
            };
        }
    };
    let (startup, disabled) = match open(ServiceAccess::QUERY_CONFIG).and_then(|s| s.query_config())
    {
        Ok(config) => match config.start_type {
            ServiceStartType::AutoStart => ("Automatic", false),
            ServiceStartType::OnDemand => ("Manual", false),
            ServiceStartType::Disabled => ("Disabled", true),
            _ => ("Other", false),
        },
        Err(_) => ("Unknown", false),
    };
    Snapshot {
        state,
        startup: startup.into(),
        disabled,
        detail: String::new(),
    }
}

fn failure(message: &str) -> Error {
    Error::Winapi(io::Error::other(message))
}

fn wait_for(service: &Service, target: ServiceState) -> windows_service::Result<()> {
    // Bound the operation even when a broken service reports endless progress.
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut last_checkpoint = None;
    let mut progress_at = Instant::now();
    loop {
        let status = service.query_status()?;
        if status.current_state == target {
            return Ok(());
        }
        if !matches!(
            status.current_state,
            ServiceState::StartPending | ServiceState::StopPending
        ) {
            return Err(failure(&format!(
                "Service reached {:?} instead of {:?} (exit: {:?})",
                status.current_state, target, status.exit_code
            )));
        }
        if last_checkpoint != Some(status.checkpoint) {
            last_checkpoint = Some(status.checkpoint);
            progress_at = Instant::now();
        }
        // SCM wait hints determine cadence; bounds prevent busy loops and long stalls.
        let hint = status.wait_hint.max(Duration::from_secs(1));
        if Instant::now() >= deadline || progress_at.elapsed() > hint {
            return Err(failure("OpenSSH service did not complete its transition."));
        }
        thread::sleep((hint / 10).clamp(Duration::from_millis(100), Duration::from_secs(1)));
    }
}

fn start(service: &Service) -> windows_service::Result<()> {
    if service.query_status()?.current_state == ServiceState::Running {
        return Ok(());
    }
    service.start(&[] as &[&OsStr])?;
    wait_for(service, ServiceState::Running)
}

fn stop(service: &Service) -> windows_service::Result<()> {
    if service.query_status()?.current_state == ServiceState::Stopped {
        return Ok(());
    }
    service.stop()?;
    wait_for(service, ServiceState::Stopped)
}

pub fn perform(action: Action) -> windows_service::Result<()> {
    match action {
        Action::Start => start(&open(ServiceAccess::QUERY_STATUS | ServiceAccess::START)?),
        Action::Stop => stop(&open(ServiceAccess::QUERY_STATUS | ServiceAccess::STOP)?),
        Action::Restart => {
            let service =
                open(ServiceAccess::QUERY_STATUS | ServiceAccess::START | ServiceAccess::STOP)?;
            stop(&service)?;
            start(&service)
        }
        Action::Manual | Action::Automatic => {
            let service = open(ServiceAccess::CHANGE_CONFIG)?;
            let start_type = if action == Action::Manual {
                SERVICE_DEMAND_START
            } else {
                SERVICE_AUTO_START
            };
            // Change ONLY start type; never rewrite the executable, account or dependencies.
            let result = unsafe {
                ChangeServiceConfigW(
                    service.raw_handle(),
                    SERVICE_NO_CHANGE,
                    start_type,
                    SERVICE_NO_CHANGE,
                    null(),
                    null(),
                    std::ptr::null_mut(),
                    null(),
                    null(),
                    null(),
                    null(),
                )
            };
            if result == 0 {
                Err(Error::Winapi(io::Error::last_os_error()))
            } else {
                Ok(())
            }
        }
    }
}

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

// The GUI runs without administrator rights. Only a fixed, single-purpose command
// in the same executable is elevated, and only after an access-denied result.
pub fn execute(action: Action) -> Result<(), String> {
    match perform(action) {
        Ok(()) => Ok(()),
        Err(err) if error_code(&err) == Some(5) => elevate(action).map_err(|e| e.to_string()),
        Err(err) => Err(err.to_string()),
    }
}

fn elevate(action: Action) -> io::Result<()> {
    let executable = wide(std::env::current_exe()?.as_os_str());
    let verb = wide(OsStr::new("runas"));
    let args = wide(OsStr::new(action.argument()));
    // The UTF-16 buffers are alive until ShellExecuteExW returns.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = executable.as_ptr();
    info.lpParameters = args.as_ptr();
    info.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if info.hProcess.is_null() {
        return Err(io::Error::other("No elevated process handle returned."));
    }
    let result = if unsafe { WaitForSingleObject(info.hProcess, INFINITE) } != WAIT_OBJECT_0 {
        Err(io::Error::last_os_error())
    } else {
        let mut code = 0;
        if unsafe { GetExitCodeProcess(info.hProcess, &mut code) } == 0 {
            Err(io::Error::last_os_error())
        } else if code != 0 {
            Err(io::Error::other("The elevated service operation failed."))
        } else {
            Ok(())
        }
    };
    unsafe { CloseHandle(info.hProcess) };
    result
}
