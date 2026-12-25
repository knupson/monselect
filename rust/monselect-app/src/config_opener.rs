use crate::tray_host::{TrayController, UiCommand};
use std::{os::windows::ffi::OsStrExt, path::Path, sync::Arc};
use windows::{
    Win32::{
        System::{
            Com::{
                CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, IServiceProvider,
            },
            Variant::VARIANT,
        },
        UI::Shell::{
            CSIDL_DESKTOP, IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows,
            SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
        },
    },
    core::{BSTR, Interface},
};

pub fn open(path: &Path, controller: &Arc<TrayController>) {
    let worker_path = path.to_owned();
    let worker_controller = controller.clone();
    // El hilo del tray puede usar otro apartamento. Los objetos COM se crean,
    // utilizan y liberan exclusivamente en este STA.
    if let Err(e) = std::thread::Builder::new()
        .name("MonSelect.OpenConfig".into())
        .spawn(move || {
            if let Err(e) = open_in_desktop_shell(&worker_path) {
                eprintln!("No se pudo abrir la configuración desde el shell del escritorio: {e}");
                worker_controller.send(UiCommand::Warning(open_failure_message(&worker_path)));
            }
        })
    {
        eprintln!("No se pudo crear el hilo para abrir la configuración: {e}");
        controller.send(UiCommand::Warning(open_failure_message(path)));
    }
}

pub(crate) fn open_failure_message(path: &Path) -> String {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    format!(
        "No se pudo abrir la configuración sin elevación. Abrí este archivo manualmente: {}",
        path.display()
    )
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
