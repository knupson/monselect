use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
};

pub fn to_parent_if_needed() {
    unsafe {
        if let Ok(current) = GetStdHandle(STD_OUTPUT_HANDLE) {
            let raw = current.0 as isize;
            if raw != 0 && raw != -1 {
                return;
            }
        }
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
