use crate::{bootstrap::Bootstrap, top_level_windows, tray_icon as app_tray_icon};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc,
    },
};
use tray_icon::{
    MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Shell::{
                NIF_INFO, NIIF_INFO, NIIF_WARNING, NIM_MODIFY, NOTIFY_ICON_INFOTIP_FLAGS,
                NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
            },
            WindowsAndMessaging::{
                DispatchMessageW, EnumThreadWindows, GetClassNameW, GetMessageW, IsIconic, MSG,
                PostMessageW, PostThreadMessageW, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
                SetForegroundWindow, ShowWindow, TranslateMessage, WM_CLOSE, WM_NULL,
            },
        },
    },
    core::{BOOL, PCWSTR, w},
};

pub const MENU_OPEN: &str = "open";
pub const MENU_APPLY_ALL: &str = "apply_all";
pub const MENU_OPEN_CONFIG: &str = "open_config";
pub const MENU_RELOAD_CONFIG: &str = "reload_config";
pub const MENU_REVERT_BORDERLESS: &str = "revert_borderless";
pub const MENU_EXIT: &str = "exit";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiCommand {
    OpenGui,
    ConfigUpdated {
        tooltip: String,
        error_balloon: Option<(&'static str, String)>,
    },
    RevertCompleted(usize),
    Warning(String),
    Exit,
}

pub struct TrayController {
    bootstrap: Arc<Bootstrap>,
    tx: mpsc::Sender<UiCommand>,
    rx: Mutex<mpsc::Receiver<UiCommand>>,
    egui_ctx: Mutex<Option<eframe::egui::Context>>,
    gui_hwnd: AtomicIsize,
    quitting: AtomicBool,
    main_thread_id: u32,
}

impl TrayController {
    pub fn new(bootstrap: Arc<Bootstrap>) -> Arc<Self> {
        let (tx, rx) = mpsc::channel();
        let main_thread_id = unsafe { GetCurrentThreadId() };
        Arc::new(Self {
            bootstrap,
            tx,
            rx: Mutex::new(rx),
            egui_ctx: Mutex::new(None),
            gui_hwnd: AtomicIsize::new(0),
            quitting: AtomicBool::new(false),
            main_thread_id,
        })
    }

    pub fn bootstrap(&self) -> &Arc<Bootstrap> {
        &self.bootstrap
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    pub fn set_egui_context(&self, ctx: eframe::egui::Context) {
        *self.egui_ctx.lock().unwrap() = Some(ctx);
    }

    pub fn set_gui_hwnd(&self, hwnd: isize) {
        self.gui_hwnd.store(hwnd, Ordering::SeqCst);
    }

    pub fn gui_hwnd(&self) -> isize {
        self.gui_hwnd.load(Ordering::SeqCst)
    }

    pub fn send(&self, cmd: UiCommand) {
        if matches!(cmd, UiCommand::Exit) {
            self.quitting.store(true, Ordering::SeqCst);
        }
        let is_open_or_exit = matches!(cmd, UiCommand::OpenGui | UiCommand::Exit);
        let _ = self.tx.send(cmd);

        if is_open_or_exit {
            let hwnd = self.gui_hwnd.load(Ordering::SeqCst);
            if hwnd != 0 {
                unsafe {
                    let h = HWND(hwnd as *mut _);
                    if self.quitting.load(Ordering::SeqCst) {
                        let _ = ShowWindow(h, SW_SHOW);
                        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                    } else {
                        if IsIconic(h).as_bool() {
                            let _ = ShowWindow(h, SW_RESTORE);
                        } else {
                            let _ = ShowWindow(h, SW_SHOW);
                        }
                        let _ = SetForegroundWindow(h);
                    }
                }
            }
        }

        if let Some(ctx) = self.egui_ctx.lock().unwrap().as_ref() {
            ctx.request_repaint();
        }
        unsafe {
            let _ = PostThreadMessageW(self.main_thread_id, WM_NULL, WPARAM(0), LPARAM(0));
        }
    }

    pub fn try_recv(&self) -> Option<UiCommand> {
        self.rx.lock().unwrap().try_recv().ok()
    }

    pub fn hide_gui_window(&self) {
        let hwnd = self.gui_hwnd.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                let _ = ShowWindow(HWND(hwnd as *mut _), SW_HIDE);
            }
        }
    }
}

pub struct TrayHost {
    icon: Option<TrayIcon>,
    bootstrap: Arc<Bootstrap>,
    controller: Arc<TrayController>,
    config_listener_id: u64,
}

impl TrayHost {
    pub fn new(bootstrap: Arc<Bootstrap>, controller: Arc<TrayController>) -> Self {
        let menu = Menu::new();
        let open_item = MenuItem::with_id(MenuId::new(MENU_OPEN), "Abrir MonSelect", true, None);
        let apply_item = MenuItem::with_id(
            MenuId::new(MENU_APPLY_ALL),
            "Aplicar reglas ahora",
            true,
            None,
        );
        let open_cfg_item = MenuItem::with_id(
            MenuId::new(MENU_OPEN_CONFIG),
            "Abrir rules.yaml",
            true,
            None,
        );
        let reload_item = MenuItem::with_id(
            MenuId::new(MENU_RELOAD_CONFIG),
            "Recargar config",
            true,
            None,
        );
        let revert_item = MenuItem::with_id(
            MenuId::new(MENU_REVERT_BORDERLESS),
            "Revertir bordes quitados (borderless)",
            true,
            None,
        );
        let exit_item = MenuItem::with_id(MenuId::new(MENU_EXIT), "Salir", true, None);

        let _ = menu.append(&open_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&apply_item);
        let _ = menu.append(&open_cfg_item);
        let _ = menu.append(&reload_item);
        let _ = menu.append(&revert_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&exit_item);

        let initial_tooltip = current_tooltip(&bootstrap);
        let icon = TrayIconBuilder::new()
            .with_icon(app_tray_icon::create())
            .with_tooltip(&initial_tooltip)
            .with_menu(Box::new(menu))
            .build()
            .ok();

        let ctrl_menu = Arc::downgrade(&controller);
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some(controller) = ctrl_menu.upgrade() {
                handle_menu_event(&controller, event.id().0.as_str());
            }
        })));

        let ctrl_tray = Arc::downgrade(&controller);
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
                && let Some(controller) = ctrl_tray.upgrade()
            {
                controller.send(UiCommand::OpenGui);
            }
        }));

        let ctrl_cfg = Arc::downgrade(&controller);
        let config_listener_id = bootstrap.subscribe_config_changed(Arc::new(move || {
            let Some(ctrl_cfg) = ctrl_cfg.upgrade() else {
                return;
            };
            let boot_cfg = ctrl_cfg.bootstrap();
            let tooltip = current_tooltip(boot_cfg);
            let error_balloon = boot_cfg
                .last_config_error()
                .map(|err| format_config_error_balloon(&err));
            ctrl_cfg.send(UiCommand::ConfigUpdated {
                tooltip,
                error_balloon,
            });
            for error in boot_cfg.take_notifications() {
                ctrl_cfg.send(UiCommand::Warning(error));
            }
        }));

        let host = Self {
            icon,
            bootstrap,
            controller,
            config_listener_id,
        };
        if let Some(err) = host.bootstrap.last_config_error() {
            let (title, body) = format_config_error_balloon(&err);
            host.show_balloon(title, &body, true);
        }
        for error in host.bootstrap.take_notifications() {
            host.controller.send(UiCommand::Warning(error));
        }
        host
    }

    pub fn controller(&self) -> &Arc<TrayController> {
        &self.controller
    }

    pub fn update_tooltip(&self, tooltip: &str) {
        if let Some(icon) = &self.icon {
            let _ = icon.set_tooltip(Some(tooltip));
        }
    }

    pub fn show_balloon(&self, title: &str, text: &str, is_warning: bool) {
        show_win32_tray_balloon(title, text, is_warning);
    }

    pub fn drain_commands(&self, mut on_open_gui: impl FnMut()) -> bool {
        while let Some(cmd) = self.controller.try_recv() {
            match cmd {
                UiCommand::OpenGui => on_open_gui(),
                UiCommand::ConfigUpdated {
                    tooltip,
                    error_balloon,
                } => {
                    self.update_tooltip(&tooltip);
                    if let Some((title, body)) = error_balloon {
                        self.show_balloon(title, &body, true);
                    }
                }
                UiCommand::RevertCompleted(restored) => {
                    let (title, body) = format_revert_balloon(restored);
                    self.show_balloon(title, &body, false);
                }
                UiCommand::Warning(error) => self.show_balloon("MonSelect", &error, true),
                UiCommand::Exit => {
                    self.bootstrap.shutdown();
                    return true;
                }
            }
        }
        false
    }

    /// Bucle de mensajes de bandeja antes de que el usuario pida abrir la GUI por primera vez.
    /// Devuelve `true` si hay que abrir la GUI, o `false` si el usuario eligió Salir.
    pub fn wait_until_open_gui_or_exit(&self) -> bool {
        let mut should_open_gui = false;
        if self.drain_commands(|| should_open_gui = true) {
            return false;
        }
        if should_open_gui {
            return true;
        }

        unsafe {
            let mut msg = MSG::default();
            loop {
                let status = GetMessageW(&mut msg, None, 0, 0).0;
                if status <= 0 {
                    return false;
                }
                if msg.message != WM_NULL {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let mut open_now = false;
                if self.drain_commands(|| open_now = true) {
                    return false;
                }
                if open_now {
                    return true;
                }
            }
        }
    }
}

impl Drop for TrayHost {
    fn drop(&mut self) {
        self.bootstrap.shutdown();
        self.bootstrap
            .unsubscribe_config_changed(self.config_listener_id);
        if let Some(icon) = self.icon.take() {
            let _ = icon.set_visible(false);
        }
    }
}

fn handle_menu_event(controller: &Arc<TrayController>, menu_id: &str) {
    match menu_id {
        MENU_OPEN => controller.send(UiCommand::OpenGui),
        MENU_APPLY_ALL => {
            let boot = controller.bootstrap().clone();
            controller.bootstrap().post(move || {
                let handles = top_level_windows::enumerate();
                boot.engine().apply_all(handles, boot.cancellation());
            });
        }
        MENU_OPEN_CONFIG => open_config_file(&controller.bootstrap().paths().rules()),
        MENU_RELOAD_CONFIG => controller.bootstrap().reload_config(),
        MENU_REVERT_BORDERLESS => {
            let boot = controller.bootstrap().clone();
            let ctrl = controller.clone();
            controller.bootstrap().post(move || {
                let restored = boot.revert_all_borderless();
                ctrl.send(UiCommand::RevertCompleted(restored));
            });
        }
        MENU_EXIT => {
            controller.send(UiCommand::Exit);
        }
        _ => {}
    }
}

pub fn open_config_file(path: &Path) {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

use std::os::windows::ffi::OsStrExt;

fn current_tooltip(bootstrap: &Bootstrap) -> String {
    let count = bootstrap.current_rule_set().rules.len();
    let err = bootstrap.last_config_error();
    format_tooltip(count, err.as_deref())
}

pub fn format_tooltip(rule_count: usize, last_config_error: Option<&str>) -> String {
    let text = if last_config_error.is_none() {
        let s = if rule_count == 1 { "" } else { "s" };
        format!("MonSelect — {rule_count} regla{s} cargada{s}")
    } else {
        "MonSelect — error de config".to_owned()
    };
    truncate_chars(&text, 63)
}

pub fn format_config_error_balloon(error: &str) -> (&'static str, String) {
    ("rules.yaml tiene un problema", truncate_chars(error, 250))
}

pub fn format_revert_balloon(restored: usize) -> (&'static str, String) {
    let body = if restored == 0 {
        "No había ninguna ventana borderless para revertir.".to_owned()
    } else {
        format!("Se restauró la barra de título en {restored} ventana(s).")
    };
    ("MonSelect", body)
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

fn show_win32_tray_balloon(title: &str, text: &str, is_warning: bool) {
    unsafe extern "system" fn find_tray_hwnd(hwnd: HWND, param: LPARAM) -> BOOL {
        unsafe {
            let mut class_buf = [0u16; 128];
            let len = GetClassNameW(hwnd, &mut class_buf);
            if len > 0 {
                let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
                if class_name.contains("tray_icon") {
                    *(param.0 as *mut HWND) = hwnd;
                    return BOOL(0);
                }
            }
        }
        BOOL(1)
    }

    unsafe {
        let mut tray_hwnd = HWND::default();
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(find_tray_hwnd),
            LPARAM(&mut tray_hwnd as *mut _ as isize),
        );
        if tray_hwnd.is_invalid() {
            return;
        }

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: tray_hwnd,
            uFlags: NIF_INFO,
            dwInfoFlags: if is_warning {
                NIIF_WARNING
            } else {
                NOTIFY_ICON_INFOTIP_FLAGS(NIIF_INFO.0)
            },
            ..Default::default()
        };

        for (dst, src) in nid
            .szInfoTitle
            .iter_mut()
            .take(63)
            .zip(title.encode_utf16())
        {
            *dst = src;
        }
        for (dst, src) in nid.szInfo.iter_mut().take(255).zip(text.encode_utf16()) {
            *dst = src;
        }

        for id in 0..=8 {
            nid.uID = id;
            if Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool() {
                break;
            }
        }
    }
}
