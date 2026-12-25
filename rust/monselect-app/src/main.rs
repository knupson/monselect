#![windows_subsystem = "windows"]

pub mod apply_log_file;
pub mod autostart;
pub mod bootstrap;
pub mod capture_window_dialog;
pub mod cli;
mod config_opener;
pub mod config_paths;
pub mod console_attach;
pub mod converters;
pub mod create_rule_dialog;
pub mod desktop_map;
pub mod diagnose_mode;
pub mod gui_window;
pub mod open_window_row;
mod resident_guard;
pub mod rule_editor_dialog;
pub mod rule_row;
#[cfg(test)]
mod tests;
pub mod tokens;
pub mod top_level_windows;
pub mod tray_host;
pub mod tray_icon;

use bootstrap::Bootstrap;
use cli::{AppCommand, parse_args};
use gui_window::GuiApp;
use monselect_core::engine::Cancellation;
use std::sync::Arc;
use tray_host::{TrayController, TrayHost, UiCommand};

fn main() {
    let code = run(std::env::args().skip(1));
    if code != 0 {
        std::process::exit(code);
    }
}

fn run<I, S>(args: I) -> i32
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    match parse_args(args) {
        AppCommand::InstallAutostart => {
            if autostart::install() {
                0
            } else {
                1
            }
        }
        AppCommand::UninstallAutostart => {
            if autostart::uninstall() {
                0
            } else {
                1
            }
        }
        AppCommand::ApplyNow => {
            console_attach::to_parent_if_needed();
            apply_now()
        }
        AppCommand::Diagnose => {
            console_attach::to_parent_if_needed();
            diagnose_mode::run()
        }
        AppCommand::Resident { open_gui } => run_resident(open_gui),
    }
}

fn apply_now() -> i32 {
    let bootstrap = Bootstrap::new();
    bootstrap.start_for_one_shot();

    let handles = top_level_windows::enumerate();
    let count = handles.len();
    bootstrap
        .engine()
        .apply_all(handles, &Cancellation::default());

    println!("reglas aplicadas a {count} ventanas");
    0
}

fn run_resident(open_gui: bool) -> i32 {
    let _resident_guard = match resident_guard::acquire(open_gui) {
        Ok(Some(guard)) => guard,
        Ok(None) => return 0,
        Err(error) => {
            gui_window::show_error_box(
                "MonSelect",
                &format!("No se pudo verificar la instancia residente: {error}"),
            );
            return 1;
        }
    };
    let bootstrap = Arc::new(Bootstrap::new());
    if let Err(e) = bootstrap.start() {
        eprintln!("No se pudo iniciar MonSelect: {e}");
        return 1;
    }

    let controller = TrayController::new(bootstrap.clone());
    let tray_host = TrayHost::new(bootstrap.clone(), controller.clone());

    let ctrl_listen = controller.clone();
    if let Err(error) =
        resident_guard::listen_open_gui(move || ctrl_listen.send(UiCommand::OpenGui))
    {
        controller.send(UiCommand::Warning(format!(
            "MonSelect --gui no va a poder abrir esta ventana desde otra instancia: {error}"
        )));
    }

    if open_gui {
        controller.send(UiCommand::OpenGui);
    }

    if !tray_host.wait_until_open_gui_or_exit() {
        bootstrap.shutdown();
        return 0;
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("MonSelect")
            .with_inner_size([1200.0, 820.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(Arc::new(tray_icon::create_egui_icon())),
        centered: true,
        ..Default::default()
    };

    let boot_for_app = bootstrap.clone();
    let res = eframe::run_native(
        "MonSelect",
        options,
        Box::new(move |cc| Ok(Box::new(GuiApp::new(cc, boot_for_app, tray_host)))),
    );
    bootstrap.shutdown();

    if res.is_err() { 1 } else { 0 }
}
