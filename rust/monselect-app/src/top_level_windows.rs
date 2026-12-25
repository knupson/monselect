use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, IsWindowVisible},
    },
    core::BOOL,
};

unsafe extern "system" fn enum_proc(hwnd: HWND, param: LPARAM) -> BOOL {
    unsafe {
        if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
            let found = &mut *(param.0 as *mut Vec<isize>);
            found.push(hwnd.0 as isize);
        }
    }
    BOOL(1)
}

pub fn enumerate() -> Vec<isize> {
    let mut found = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut found as *mut _ as isize));
    }
    found
}
