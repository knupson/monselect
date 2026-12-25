use monselect_core::{
    engine::WindowWatcher,
    win32::{Win32WindowSystem, ex_style},
    windows::{WindowDescriber, WindowInfo, WindowProbe, WindowSystem},
};
use std::sync::Arc;

pub fn run() -> i32 {
    let system: Arc<dyn WindowSystem> = Arc::new(Win32WindowSystem);
    let probe = Arc::new(WindowProbe::new(system.clone(), None));

    let sys_cb = system.clone();
    let probe_cb = probe.clone();
    let appeared = Arc::new(move |hwnd: isize| {
        let Ok(Some(info)) = probe_cb.describe(hwnd) else {
            return;
        };
        let owner = sys_cb.has_owner(hwnd);
        let ex_style = sys_cb.get_ex_style(hwnd);
        print!("{}", format_diagnose_block(&info, owner, ex_style));
    });
    let destroyed = Arc::new(|_: isize| {});

    let _watcher = match WindowWatcher::start(appeared, destroyed) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("No se pudo iniciar WindowWatcher: {e}");
            return 1;
        }
    };

    println!("MonSelect --diagnose. Abrí aplicaciones. Enter para salir.");
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    0
}

pub fn format_diagnose_block(info: &WindowInfo, owner: bool, ex_style: u32) -> String {
    let mut out = String::new();
    out.push_str(&"-".repeat(70));
    out.push('\n');
    out.push_str(&format!("hwnd    : 0x{:X}\n", info.handle));
    out.push_str(&format!(
        "title   : {}\n",
        if info.title.is_empty() {
            "<sin titulo>"
        } else {
            &info.title
        }
    ));
    out.push_str(&format!(
        "exe     : {}\n",
        info.exe_path.as_deref().unwrap_or("<sin acceso>")
    ));
    out.push_str(&format!(
        "cmdline : {}\n",
        info.command_line.as_deref().unwrap_or("<sin acceso>")
    ));
    out.push_str(&format!("class   : {}\n", info.class_name));
    out.push_str(&format!("state   : {:?}\n", info.current_state));
    out.push_str(&format!("bounds  : {}\n", info.bounds));
    out.push_str(&format!(
        "visible : {}   dueno: {}   exstyle: 0x{:08X}{}\n",
        if info.is_visible { "si" } else { "NO" },
        if owner { "SI" } else { "no" },
        ex_style,
        ex_style_notes(ex_style)
    ));
    out.push_str(if info.is_application_window {
        "motor   : la evalua contra las reglas\n"
    } else {
        "motor   : LA DESCARTA — es auxiliar, no una ventana de aplicacion\n"
    });
    out
}

pub fn ex_style_notes(ex: u32) -> String {
    let mut notes = Vec::new();
    if (ex & ex_style::TOOL_WINDOW) != 0 {
        notes.push("TOOLWINDOW");
    }
    if (ex & ex_style::APP_WINDOW) != 0 {
        notes.push("APPWINDOW");
    }
    if notes.is_empty() {
        String::new()
    } else {
        format!(" ({})", notes.join("|"))
    }
}
