use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::{
            Com::{
                CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, IServiceProvider,
            },
            SystemInformation::GetSystemDirectoryW,
            Threading::{
                CreateProcessW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
            },
            Variant::VARIANT,
        },
        UI::Shell::{
            CSIDL_DESKTOP, IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows,
            SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
        },
    },
    core::{BSTR, Interface, PCWSTR, PWSTR},
};

pub fn open(path: &Path) {
    let worker_path = path.to_owned();
    // El hilo del tray puede usar otro apartamento. Los objetos COM se crean,
    // utilizan y liberan exclusivamente en este STA.
    if let Err(e) = std::thread::Builder::new()
        .name("MonSelect.OpenConfig".into())
        .spawn(move || {
            let path = worker_path;
            if let Err(e) = open_in_desktop_shell(&path) {
                eprintln!("No se pudo abrir la configuración desde el shell del escritorio: {e}");
                if let Err(e) = open_in_notepad(&path) {
                    eprintln!("No se pudo abrir la configuración con el Bloc de notas: {e}");
                }
            }
        })
    {
        eprintln!("No se pudo crear el hilo para abrir la configuración: {e}");
        if let Err(e) = open_in_notepad(path) {
            eprintln!("No se pudo abrir la configuración con el Bloc de notas: {e}");
        }
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

fn open_in_desktop_shell(path: &Path) -> windows::core::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let shell_windows: IShellWindows =
            CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let empty = VARIANT::default();
        let desktop_location = VARIANT::from(CSIDL_DESKTOP as i32);
        let mut hwnd = 0;
        let desktop = shell_windows.FindWindowSW(
            &desktop_location,
            &empty,
            SWC_DESKTOP,
            &mut hwnd,
            SWFO_NEEDDISPATCH,
        )?;
        let provider: IServiceProvider = desktop.cast()?;
        let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        let folder: IShellFolderViewDual = view.GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = folder.Application()?.cast()?;
        let file = BSTR::from_wide(&path.as_os_str().encode_wide().collect::<Vec<_>>());
        shell.ShellExecute(
            &file,
            &empty,
            &empty,
            &VARIANT::from("open"),
            &VARIANT::from(1i32),
        )
    }
}

pub(crate) fn system_notepad_path() -> std::io::Result<PathBuf> {
    let mut buffer = vec![0u16; 260];
    loop {
        let len = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
        if len == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if len >= buffer.len() {
            buffer.resize(len + 1, 0);
            continue;
        }
        let path = PathBuf::from(OsString::from_wide(&buffer[..len])).join("notepad.exe");
        if !path.is_absolute() {
            return Err(std::io::Error::other(
                "El directorio del sistema no es absoluto",
            ));
        }
        return Ok(path);
    }
}

// Reglas de argumentos de CreateProcess/CommandLineToArgvW, sin pasar por cmd.exe.
pub(crate) fn notepad_command_line(exe: &Path, file: &Path) -> std::io::Result<Vec<u16>> {
    if !exe.is_absolute() || !file.is_absolute() {
        return Err(std::io::Error::other("Se requieren rutas absolutas"));
    }
    let mut command = Vec::new();
    for (index, path) in [exe, file].iter().enumerate() {
        if index != 0 {
            command.push(b' ' as u16);
        }
        command.push(b'"' as u16);
        let mut slashes = 0;
        for unit in path.as_os_str().encode_wide() {
            if unit == 0 {
                return Err(std::io::Error::other("La ruta contiene NUL"));
            }
            if unit == b'\\' as u16 {
                slashes += 1;
                continue;
            }
            command.extend(std::iter::repeat_n(
                b'\\' as u16,
                slashes * if unit == b'"' as u16 { 2 } else { 1 },
            ));
            slashes = 0;
            if unit == b'"' as u16 {
                command.push(b'\\' as u16);
            }
            command.push(unit);
        }
        command.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2));
        command.push(b'"' as u16);
    }
    command.push(0);
    Ok(command)
}

fn open_in_notepad(path: &Path) -> std::io::Result<()> {
    let exe = system_notepad_path()?;
    let mut command = notepad_command_line(&exe, path)?;
    let application: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            PCWSTR(application.as_ptr()),
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(0),
            None,
            None,
            &startup,
            &mut process,
        )
        .map_err(std::io::Error::other)?;
        let _ = CloseHandle(process.hThread);
        let _ = CloseHandle(process.hProcess);
    }
    Ok(())
}
