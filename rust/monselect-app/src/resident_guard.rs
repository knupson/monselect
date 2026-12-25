use crate::gui_window::show_info_box;
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_NO_MORE_FILES, GetLastError, HANDLE, HLOCAL,
            LocalFree, WAIT_OBJECT_0,
        },
        Security::{
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Threading::{
                CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, ReleaseMutex,
                SetEvent, WaitForSingleObject,
            },
        },
    },
    core::w,
};

pub struct ResidentGuard(HANDLE);

impl Drop for ResidentGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ResidentDecision {
    Start,
    Exit(Option<&'static str>),
}

pub(crate) fn decision(
    already_held: bool,
    csharp_running: bool,
    open_gui: bool,
) -> ResidentDecision {
    if csharp_running {
        ResidentDecision::Exit(Some(
            "MonSelect.App.exe (la versión C#) está corriendo. Cerrala antes de iniciar MonSelect Rust.",
        ))
    } else if already_held {
        ResidentDecision::Exit(open_gui.then_some("MonSelect ya está corriendo."))
    } else {
        ResidentDecision::Start
    }
}

pub(crate) fn is_csharp_process(name: &str) -> bool {
    name.eq_ignore_ascii_case("MonSelect.App.exe")
}

fn csharp_running() -> windows::core::Result<bool> {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let result = (|| {
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut next = Process32FirstW(snapshot, &mut entry);
            loop {
                if let Err(error) = next {
                    return if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                        Ok(false)
                    } else {
                        Err(error)
                    };
                }
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                if is_csharp_process(&String::from_utf16_lossy(&entry.szExeFile[..len])) {
                    return Ok(true);
                }
                next = Process32NextW(snapshot, &mut entry);
            }
        })();
        let _ = CloseHandle(snapshot);
        result
    }
}

pub fn acquire(open_gui: bool) -> windows::core::Result<Option<ResidentGuard>> {
    unsafe {
        let shared = SharedAttributes::new()?;
        let handle = CreateMutexW(Some(shared.get()), true, w!("Local\\MonSelect.Resident"))?;
        let already_held = GetLastError() == ERROR_ALREADY_EXISTS;
        let csharp = match csharp_running() {
            Ok(running) => running,
            Err(error) => {
                if !already_held {
                    let _ = ReleaseMutex(handle);
                }
                let _ = CloseHandle(handle);
                return Err(error);
            }
        };
        match decision(already_held, csharp, open_gui) {
            ResidentDecision::Start => Ok(Some(ResidentGuard(handle))),
            ResidentDecision::Exit(message) => {
                if !already_held {
                    let _ = ReleaseMutex(handle);
                }
                let _ = CloseHandle(handle);
                // --gui con la residente viva: que ella abra su ventana.
                if already_held && !csharp && open_gui && signal_open_gui() {
                    return Ok(None);
                }
                if let Some(message) = message {
                    show_info_box("MonSelect", message);
                }
                Ok(None)
            }
        }
    }
}

const OPEN_GUI_EVENT: windows::core::PCWSTR = w!("Local\\MonSelect.OpenGui");

/// Avisa a la instancia residente que abra su ventana. Falso si no hay quién escuche.
fn signal_open_gui() -> bool {
    unsafe {
        match OpenEventW(EVENT_MODIFY_STATE, false, OPEN_GUI_EVENT) {
            Ok(event) => {
                let ok = SetEvent(event).is_ok();
                let _ = CloseHandle(event);
                ok
            }
            Err(_) => false,
        }
    }
}

/// La residente escucha el pedido de otra instancia lanzada con --gui.
/// El evento vive lo que vive el proceso.
pub fn listen_open_gui(on_signal: impl Fn() + Send + 'static) -> windows::core::Result<()> {
    let shared = SharedAttributes::new()?;
    let event = unsafe { CreateEventW(Some(shared.get()), false, false, OPEN_GUI_EVENT)? };
    let raw = event.0 as isize;
    std::thread::Builder::new()
        .name("monselect-open-gui".into())
        .spawn(move || {
            let event = HANDLE(raw as *mut _);
            while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
                on_signal();
            }
        })
        .map_err(|e| windows::core::Error::new(windows::core::HRESULT(-1), e.to_string()))?;
    Ok(())
}

/// La residente corre elevada (tarea con RunLevel Highest). Sin este descriptor,
/// una instancia lanzada desde una consola común no puede abrir el mutex ni el
/// evento: el DACL por defecto de un token elevado y la etiqueta de integridad
/// alta se lo niegan. Acceso total a usuarios interactivos, SYSTEM y
/// administradores; etiqueta de integridad baja sin escritura hacia arriba.
const SHARED_SDDL: windows::core::PCWSTR =
    w!("D:(A;;GA;;;IU)(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NW;;;LW)");

struct SharedAttributes {
    attributes: SECURITY_ATTRIBUTES,
    descriptor: PSECURITY_DESCRIPTOR,
}

impl SharedAttributes {
    fn new() -> windows::core::Result<Self> {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                SHARED_SDDL,
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )?;
        }
        Ok(Self {
            attributes: SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor.0,
                bInheritHandle: false.into(),
            },
            descriptor,
        })
    }

    fn get(&self) -> *const SECURITY_ATTRIBUTES {
        &self.attributes
    }
}

impl Drop for SharedAttributes {
    fn drop(&mut self) {
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.descriptor.0)));
        }
    }
}
