use crate::gui_window::show_info_box;
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES,
            GetLastError, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0,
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
                CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, OpenMutexW,
                ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE, SetEvent, WaitForSingleObject,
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

const RESIDENT_MUTEX: windows::core::PCWSTR = w!("Local\\MonSelect.Resident");
const OPEN_GUI_EVENT: windows::core::PCWSTR = w!("Local\\MonSelect.OpenGui");

/// La residente corre elevada (tarea con RunLevel Highest) y una instancia
/// lanzada desde una consola común tiene que poder detectarla y pedirle la
/// ventana. Cada objeto da a los usuarios interactivos sólo lo que hace falta:
/// el mutex, SYNCHRONIZE para comprobar que existe; el evento,
/// EVENT_MODIFY_STATE | SYNCHRONIZE para dispararlo. Etiqueta de integridad
/// media: un proceso en sandbox (integridad baja) no los alcanza.
const MUTEX_SDDL: windows::core::PCWSTR =
    w!("D:(A;;0x00100000;;;IU)(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NWNRNX;;;ME)");
const EVENT_SDDL: windows::core::PCWSTR =
    w!("D:(A;;0x00100002;;;IU)(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NWNRNX;;;ME)");

/// Entre dos aperturas pedidas desde afuera: varios --gui seguidos, o un evento
/// disparado en bucle, terminan en una sola apertura por intervalo.
const OPEN_GUI_MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// Hay otra residente si el mutex existe, aunque no nos deje abrirlo.
fn resident_exists() -> bool {
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, RESIDENT_MUTEX) {
            Ok(handle) => {
                let _ = CloseHandle(handle);
                true
            }
            Err(error) => error.code() != ERROR_FILE_NOT_FOUND.to_hresult(),
        }
    }
}

pub fn acquire(open_gui: bool) -> windows::core::Result<Option<ResidentGuard>> {
    let already_held = resident_exists();
    let csharp = csharp_running()?;
    match decision(already_held, csharp, open_gui) {
        ResidentDecision::Start => unsafe {
            let attributes = SharedAttributes::new(MUTEX_SDDL)?;
            let handle = CreateMutexW(Some(attributes.get()), true, RESIDENT_MUTEX)?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                // Otra instancia lo creó entre la comprobación y acá.
                let _ = CloseHandle(handle);
                if open_gui {
                    signal_open_gui();
                }
                return Ok(None);
            }
            Ok(Some(ResidentGuard(handle)))
        },
        ResidentDecision::Exit(message) => {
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
    let attributes = SharedAttributes::new(EVENT_SDDL)?;
    let event = unsafe { CreateEventW(Some(attributes.get()), false, false, OPEN_GUI_EVENT)? };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // Lo creó otro proceso antes que nosotros: no es nuestro, no lo usamos.
        unsafe {
            let _ = CloseHandle(event);
        }
        return Err(windows::core::Error::new(
            ERROR_ALREADY_EXISTS.to_hresult(),
            "otro proceso ya creó Local\\MonSelect.OpenGui",
        ));
    }
    let raw = event.0 as isize;
    std::thread::Builder::new()
        .name("monselect-open-gui".into())
        .spawn(move || {
            let event = HANDLE(raw as *mut _);
            while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
                on_signal();
                // Evento auto-reset: lo que llegue durante la pausa queda en
                // una sola señal pendiente.
                std::thread::sleep(OPEN_GUI_MIN_INTERVAL);
            }
        })
        .map_err(|e| windows::core::Error::new(windows::core::HRESULT(-1), e.to_string()))?;
    Ok(())
}

struct SharedAttributes {
    attributes: SECURITY_ATTRIBUTES,
    descriptor: PSECURITY_DESCRIPTOR,
}

impl SharedAttributes {
    fn new(sddl: windows::core::PCWSTR) -> windows::core::Result<Self> {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl,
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
