//! Служба `VergeTunnel`: пайп и остановка движка по-виндовому.

use std::ffi::OsString;
use std::fs::File;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows_sys::Win32::System::Console::{
    AttachConsole, CTRL_BREAK_EVENT, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::client::ADDRESS;
use crate::server::serve;
use crate::tunnel::{Dns, Tunnel};

const NAME: &str = "VergeTunnel";
/// Система и администраторы — полный доступ, пользователи — чтение и запись:
/// приложение работает без прав администратора.
const SDDL: &str = "D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;BU)";

/// Сетевых сервисов на Windows нет.
struct NoDns;

impl Dns for NoDns {
    fn set(&mut self, _service: &str) -> Result<(), String> {
        Ok(())
    }
    fn restore(&mut self) {}
}

pub(crate) struct Job(HANDLE);

// SAFETY: дескриптор объекта ядра можно закрыть из любого потока.
unsafe impl Send for Job {}

impl Job {
    pub fn attach(child: &Child) -> Self {
        // SAFETY: дескрипторы валидны, структура передаётся со своим размером.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            );
            AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE);
            Self(job)
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: дескриптор создан в attach и закрывается один раз.
        unsafe { CloseHandle(self.0) };
    }
}

pub(crate) fn prepare(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

unsafe extern "system" fn ignore_break(_event: u32) -> i32 {
    1
}

/// Убитый `TerminateProcess` sing-box не снимает wintun-адаптер, и следующий
/// запуск падает. Поэтому сначала CTRL_BREAK через консоль движка.
pub(crate) fn ask_to_exit(child: &Child) {
    // SAFETY: вызовы без указателей на наши данные; обработчик статический.
    unsafe {
        FreeConsole();
        if AttachConsole(child.id()) == 0 {
            return;
        }
        // Событие получают все на консоли, включая нас.
        if SetConsoleCtrlHandler(Some(ignore_break), 1) != 0 {
            GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, 0);
            thread::sleep(Duration::from_millis(100));
        }
        FreeConsole();
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn create_instance(security: &SECURITY_ATTRIBUTES) -> Option<File> {
    // SAFETY: имя завершено нулём, атрибуты живут на время вызова.
    let handle = unsafe {
        CreateNamedPipeW(
            wide(ADDRESS).as_ptr(),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            security,
        )
    };
    // SAFETY: дескриптор только что создан и ничей; `File` его закроет.
    (handle != INVALID_HANDLE_VALUE).then(|| unsafe { File::from_raw_handle(handle.cast()) })
}

/// Приём подключений. Следующий экземпляр создаётся до того, как занят
/// текущий: иначе клиент попал бы в зазор и счёл службу недоступной.
fn accept(tunnel: Arc<Mutex<Tunnel>>, stop: Arc<AtomicBool>) {
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: строка завершена нулём, выходной указатель на стеке.
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide(SDDL).as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 {
        return;
    }
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let mut next = create_instance(&security);
    for id in 0.. {
        let Some(pipe) = next.take() else { break };
        // SAFETY: дескриптор открыт, пайп синхронный.
        let connected = unsafe {
            ConnectNamedPipe(pipe.as_raw_handle().cast(), std::ptr::null_mut()) != 0
                || GetLastError() == ERROR_PIPE_CONNECTED
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        next = create_instance(&security);
        if connected {
            let tunnel = tunnel.clone();
            thread::spawn(move || serve(pipe, &tunnel, id));
        }
    }
    // SAFETY: дескриптор выделен системой при разборе SDDL.
    unsafe { LocalFree(descriptor) };
}

fn work_dir() -> PathBuf {
    std::env::var_os("ProgramData").map_or_else(|| r"C:\ProgramData".into(), PathBuf::from).join("Verge")
}

fn status(state: ServiceState) -> ServiceStatus {
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted: if state == ServiceState::Running {
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
        } else {
            ServiceControlAccept::empty()
        },
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::from_secs(10),
        process_id: None,
    }
}

fn service() -> windows_service::Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let requested = stop.clone();
    let handle = service_control_handler::register(NAME, move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            requested.store(true, Ordering::Relaxed);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;
    handle.set_service_status(status(ServiceState::Running))?;

    // Движок берём свой, рядом со службой: путь от клиента не принимается.
    let engine = std::env::current_exe().unwrap_or_default().with_file_name("sing-box.exe");
    let tunnel = Arc::new(Mutex::new(Tunnel::new(engine, work_dir(), Box::new(NoDns))));
    let (accepting, stopping) = (tunnel.clone(), stop.clone());
    thread::spawn(move || accept(accepting, stopping));

    while !stop.load(Ordering::Relaxed) {
        tunnel.lock().unwrap_or_else(|e| e.into_inner()).tick();
        thread::sleep(Duration::from_millis(200));
    }
    handle.set_service_status(status(ServiceState::StopPending))?;
    // Осиротевший sing-box продолжил бы держать весь трафик системы.
    tunnel.lock().unwrap_or_else(|e| e.into_inner()).stop();
    // Будим `ConnectNamedPipe`, подключившись к себе.
    let _ = File::options().read(true).write(true).open(ADDRESS);
    handle.set_service_status(status(ServiceState::Stopped))
}

fn service_main(_arguments: Vec<OsString>) {
    let _ = service();
}

define_windows_service!(ffi_service_main, service_main);

pub fn run() -> ExitCode {
    match service_dispatcher::start(NAME, ffi_service_main) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
