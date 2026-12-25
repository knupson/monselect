use super::*;
use crate::{
    monitors::{MonitorId, MonitorInfo, MonitorSystem},
    windows::{self, StyleStore, WindowDescriber, WindowInfo, WindowState, WindowSystem},
};
use ::windows::{
    Wdk::System::Threading::{NtQueryInformationProcess, PROCESSINFOCLASS},
    Win32::{
        Devices::Display::*,
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Security::Cryptography::*,
        System::{Diagnostics::Debug::ReadProcessMemory, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, PCWSTR, PWSTR},
};
use std::{
    collections::HashMap,
    mem::size_of,
    path::Path,
    sync::{Arc, Mutex},
};
fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}
fn rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}
fn native_rect(r: Rect) -> RECT {
    RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}
fn utf16(v: &[u16]) -> String {
    String::from_utf16_lossy(&v[..v.iter().position(|n| *n == 0).unwrap_or(v.len())])
}
struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub struct FileMutex {
    handle: OwnedHandle,
}
impl FileMutex {
    pub fn acquire(path: &Path) -> std::io::Result<Self> {
        unsafe {
            let full = std::path::absolute(path)?.to_string_lossy().to_uppercase();
            let mut hash = [0u8; 32];
            BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, full.as_bytes(), &mut hash)
                .ok()
                .map_err(std::io::Error::other)?;
            let digest = hash.iter().map(|b| format!("{b:02X}")).collect::<String>();
            let name = format!("Local\\MonSelect.Rules.{digest}")
                .encode_utf16()
                .chain(Some(0))
                .collect::<Vec<_>>();
            let handle = OwnedHandle(
                CreateMutexW(None, false, PCWSTR(name.as_ptr())).map_err(std::io::Error::other)?,
            );
            match WaitForSingleObject(handle.0, 10_000) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self { handle }),
                _ => Err(std::io::Error::other(
                    "rules.yaml está siendo modificado por otro proceso de MonSelect; probá de nuevo en un momento.",
                )),
            }
        }
    }
}
impl Drop for FileMutex {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.handle.0);
        }
    }
}
pub struct Win32WindowSystem;
impl WindowSystem for Win32WindowSystem {
    fn process_id_of(&self, h: isize) -> u32 {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd(h), Some(&mut pid));
        }
        pid
    }
    fn start_ticks_of(&self, pid: u32) -> i64 {
        start_ticks(pid)
    }
    fn is_window(&self, h: isize) -> bool {
        unsafe { IsWindow(Some(hwnd(h))).as_bool() }
    }
    fn is_visible(&self, h: isize) -> bool {
        unsafe { IsWindowVisible(hwnd(h)).as_bool() }
    }
    fn get_bounds(&self, h: isize) -> Rect {
        unsafe {
            let mut r = RECT::default();
            if GetWindowRect(hwnd(h), &mut r).is_ok() {
                rect(r)
            } else {
                Rect::default()
            }
        }
    }
    fn get_visible_bounds(&self, h: isize) -> Rect {
        unsafe {
            let mut r = RECT::default();
            if DwmGetWindowAttribute(
                hwnd(h),
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut r as *mut _ as *mut _,
                size_of::<RECT>() as u32,
            )
            .is_ok()
            {
                rect(r)
            } else {
                self.get_bounds(h)
            }
        }
    }
    fn set_square_corners(&self, h: isize) {
        unsafe {
            let p = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd(h),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &p as *const _ as *const _,
                size_of_val(&p) as u32,
            );
        }
    }
    fn get_style(&self, h: isize) -> u32 {
        unsafe { GetWindowLongPtrW(hwnd(h), GWL_STYLE) as u32 }
    }
    fn get_ex_style(&self, h: isize) -> u32 {
        unsafe { GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE) as u32 }
    }
    fn has_owner(&self, h: isize) -> bool {
        unsafe { GetWindow(hwnd(h), GW_OWNER).is_ok_and(|w| !w.is_invalid()) }
    }
    fn set_style(&self, h: isize, s: u32) -> windows::Result<()> {
        unsafe {
            SetWindowLongPtrW(hwnd(h), GWL_STYLE, s as isize);
        };
        Ok(())
    }
    fn apply_frame_change(&self, h: isize) -> windows::Result<()> {
        unsafe {
            let _ = SetWindowPos(
                hwnd(h),
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        };
        Ok(())
    }
    fn set_placement(&self, h: isize, s: ShowCommand, r: Rect) -> windows::Result<()> {
        unsafe {
            let mut p = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(hwnd(h), &mut p).is_ok() {
                p.showCmd = s as u32;
                p.rcNormalPosition = native_rect(r);
                let _ = SetWindowPlacement(hwnd(h), &p);
            }
        }
        Ok(())
    }
    fn show(&self, h: isize, s: ShowCommand) -> windows::Result<()> {
        unsafe {
            let _ = ShowWindow(hwnd(h), SHOW_WINDOW_CMD(s as i32));
        }
        Ok(())
    }
    fn measure_content_inset(&self, h: isize) -> i32 {
        unsafe {
            let visible = self.get_visible_bounds(h);
            if visible.is_empty() {
                return 0;
            }
            let mut child = GetWindow(hwnd(h), GW_CHILD).unwrap_or_default();
            let mut largest = None;
            let mut area = 0i64;
            while !child.is_invalid() {
                let mut r = RECT::default();
                if IsWindowVisible(child).as_bool() && GetWindowRect(child, &mut r).is_ok() {
                    let r = rect(r);
                    let a = i64::from(r.width().max(0)) * i64::from(r.height().max(0));
                    if a > area {
                        area = a;
                        largest = Some(r);
                    }
                }
                child = GetWindow(child, GW_HWNDNEXT).unwrap_or_default();
            }
            let Some(c) = largest else {
                return 0;
            };
            let left = c.left - visible.left;
            let right = visible.right - c.right;
            let bottom = visible.bottom - c.bottom;
            if left > 0 && left <= 4 && left == right && left == bottom {
                left
            } else {
                0
            }
        }
    }
}
pub fn exe_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OwnedHandle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut buffer = vec![0u16; 1024];
        let mut len = 1024;
        QueryFullProcessImageNameW(
            h.0,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }
}
pub fn start_ticks(pid: u32) -> i64 {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return 0;
        };
        let h = OwnedHandle(h);
        let mut created = FILETIME::default();
        let mut exit = created;
        let mut kernel = created;
        let mut user = created;
        if GetProcessTimes(h.0, &mut created, &mut exit, &mut kernel, &mut user).is_err() {
            return 0;
        }
        local_start_ticks(&created, None).unwrap_or(0)
    }
}
fn local_start_ticks(
    created: &FILETIME,
    zone: Option<&::windows::Win32::System::Time::DYNAMIC_TIME_ZONE_INFORMATION>,
) -> Option<i64> {
    use ::windows::Win32::System::Time::*;
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    let mut local_filetime = FILETIME::default();
    unsafe {
        FileTimeToSystemTime(created, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTimeEx(zone.map(|z| z as *const _), &utc, &mut local).ok()?;
        SystemTimeToFileTime(&local, &mut local_filetime).ok()?;
    }
    // SYSTEMTIME conserva milisegundos; FILETIME y DateTime tienen pasos de 100 ns.
    let raw = ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64;
    let ticks =
        ((local_filetime.dwHighDateTime as u64) << 32) | local_filetime.dwLowDateTime as u64;
    Some((ticks + raw % 10_000) as i64 + 504911232000000000)
}

#[repr(C)]
#[derive(Default)]
struct BasicInfo {
    reserved1: isize,
    peb: isize,
    reserved2: [isize; 2],
    pid: usize,
    reserved3: isize,
}
#[repr(C)]
#[derive(Default)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: isize,
}
unsafe fn read<T: Default>(h: HANDLE, address: isize) -> Option<T> {
    unsafe {
        let mut value = T::default();
        let mut read = 0;
        ReadProcessMemory(
            h,
            address as *const _,
            &mut value as *mut _ as *mut _,
            size_of::<T>(),
            Some(&mut read),
        )
        .ok()?;
        (read == size_of::<T>()).then_some(value)
    }
}
fn command_line_buffer(length: u16) -> Vec<u8> {
    vec![0u8; usize::from(length)]
}
fn decode_command_line(bytes: &[u8]) -> String {
    let units = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect::<Vec<_>>();
    String::from_utf16_lossy(&units)
}
fn device_path<'a>(paths: &'a HashMap<String, String>, gdi: &str) -> Option<&'a String> {
    paths
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(gdi))
        .map(|(_, path)| path)
}
pub fn command_line(pid: u32) -> Option<String> {
    unsafe {
        let h = OwnedHandle(
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                false,
                pid,
            )
            .ok()?,
        );
        let mut process_machine =
            ::windows::Win32::System::SystemInformation::IMAGE_FILE_MACHINE(0);
        let mut native_machine = process_machine;
        if IsWow64Process2(h.0, &mut process_machine, Some(&mut native_machine)).is_err()
            || process_machine.0 != 0
            || native_machine.0 != 0x8664
        {
            return None;
        }
        let mut info = BasicInfo::default();
        let mut returned = 0;
        NtQueryInformationProcess(
            h.0,
            PROCESSINFOCLASS(0),
            &mut info as *mut _ as *mut _,
            size_of::<BasicInfo>() as u32,
            &mut returned,
        )
        .ok()
        .ok()?;
        if info.peb == 0 {
            return None;
        }
        let parameters: isize = read(h.0, info.peb + 0x20)?;
        let line: UnicodeString = read(h.0, parameters + 0x70)?;
        if line.length == 0 || line.buffer == 0 {
            return None;
        }
        let mut data = command_line_buffer(line.length);
        let mut got = 0;
        ReadProcessMemory(
            h.0,
            line.buffer as *const _,
            data.as_mut_ptr() as *mut _,
            line.length as usize,
            Some(&mut got),
        )
        .ok()?;
        if got != line.length as usize {
            return None;
        }
        Some(decode_command_line(&data))
    }
}
type ProcessFacts = (Option<String>, Option<String>, i64);
pub struct WindowProbe {
    pub system: Arc<dyn WindowSystem>,
    pub styles: Option<Arc<Mutex<StyleStore>>>,
    cache: Mutex<HashMap<u32, ProcessFacts>>,
}
impl WindowProbe {
    pub fn new(system: Arc<dyn WindowSystem>, styles: Option<Arc<Mutex<StyleStore>>>) -> Self {
        Self {
            system,
            styles,
            cache: Mutex::default(),
        }
    }
    fn facts(&self, pid: u32) -> (Option<String>, Option<String>, i64) {
        let ticks = start_ticks(pid);
        let mut cache = self.cache.lock().unwrap();
        if let Some(c) = cache.get(&pid)
            && c.2 == ticks
        {
            return c.clone();
        }
        let facts = (exe_path(pid), command_line(pid), ticks);
        if facts.0.is_some() && facts.1.is_some() {
            cache.insert(pid, facts.clone());
        }
        facts
    }
    pub fn style_as_created(&self, h: isize, pid: u32, ticks: i64, current: u32) -> u32 {
        self.styles
            .as_ref()
            .and_then(|s| s.lock().unwrap().get(h).cloned())
            .filter(|r| r.process_id == pid && r.process_start_ticks == ticks)
            .map(|r| r.original_style)
            .unwrap_or(current)
    }
}
impl WindowDescriber for WindowProbe {
    fn describe(&self, h: isize) -> windows::Result<Option<WindowInfo>> {
        unsafe {
            if !self.system.is_window(h) {
                return Ok(None);
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd(h), Some(&mut pid));
            let (exe_path, command_line, ticks) = self.facts(pid);
            let s = self.system.get_style(h);
            let is_visible = self.system.is_visible(h);
            let current_state = if s & style::MINIMIZE != 0 {
                WindowState::Minimized
            } else if s & style::MAXIMIZE != 0 {
                if is_borderless(s) {
                    WindowState::Borderless
                } else {
                    WindowState::Maximized
                }
            } else {
                WindowState::Normal
            };
            let mut class = vec![0u16; 256];
            let n = GetClassNameW(hwnd(h), &mut class);
            let class_name = String::from_utf16_lossy(&class[..n.max(0) as usize]);
            let mut title = vec![0u16; (GetWindowTextLengthW(hwnd(h)).max(0) + 1) as usize];
            let n = GetWindowTextW(hwnd(h), &mut title);
            let title = String::from_utf16_lossy(&title[..n.max(0) as usize]);
            Ok(Some(WindowInfo {
                handle: h,
                process_id: pid,
                exe_path,
                command_line,
                class_name,
                title,
                aumid: None,
                bounds: self.system.get_bounds(h),
                current_state,
                is_visible,
                is_application_window: is_application_window(
                    is_visible,
                    self.system.has_owner(h),
                    self.style_as_created(h, pid, ticks, s),
                    self.system.get_ex_style(h),
                ),
            }))
        }
    }
    fn start_ticks_of(&self, pid: u32) -> i64 {
        self.facts(pid).2
    }
    fn measure_content_inset(&self, h: isize) -> i32 {
        self.system.measure_content_inset(h)
    }
}
pub struct Win32MonitorSystem;
impl Win32MonitorSystem {
    fn paths() -> HashMap<String, String> {
        unsafe {
            let mut result = HashMap::new();
            for _ in 0..2 {
                let mut pc = 0;
                let mut mc = 0;
                if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut pc, &mut mc)
                    != ERROR_SUCCESS
                {
                    break;
                }
                let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); pc as usize];
                let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mc as usize];
                let status = QueryDisplayConfig(
                    QDC_ONLY_ACTIVE_PATHS,
                    &mut pc,
                    paths.as_mut_ptr(),
                    &mut mc,
                    modes.as_mut_ptr(),
                    None,
                );
                if status == ERROR_INSUFFICIENT_BUFFER {
                    continue;
                }
                if status != ERROR_SUCCESS {
                    break;
                }
                for p in paths.iter().take(pc as usize) {
                    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
                    source.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                        size: size_of_val(&source) as u32,
                        adapterId: p.sourceInfo.adapterId,
                        id: p.sourceInfo.id,
                    };
                    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
                    target.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                        size: size_of_val(&target) as u32,
                        adapterId: p.targetInfo.adapterId,
                        id: p.targetInfo.id,
                    };
                    if DisplayConfigGetDeviceInfo(&mut source.header) == 0
                        && DisplayConfigGetDeviceInfo(&mut target.header) == 0
                    {
                        result.insert(
                            utf16(&source.viewGdiDeviceName),
                            utf16(&target.monitorDevicePath),
                        );
                    }
                }
                break;
            }
            result
        }
    }
}
impl MonitorSystem for Win32MonitorSystem {
    fn get_monitors(&self) -> Vec<MonitorInfo> {
        unsafe {
            unsafe extern "system" fn callback(
                h: HMONITOR,
                _: HDC,
                _: *mut RECT,
                data: LPARAM,
            ) -> BOOL {
                unsafe {
                    let out = &mut *(data.0 as *mut Vec<(String, Rect, Rect, bool)>);
                    let mut info = MONITORINFOEXW::default();
                    info.monitorInfo.cbSize = size_of_val(&info) as u32;
                    if GetMonitorInfoW(h, &mut info.monitorInfo).as_bool() {
                        out.push((
                            utf16(&info.szDevice),
                            rect(info.monitorInfo.rcMonitor),
                            rect(info.monitorInfo.rcWork),
                            info.monitorInfo.dwFlags & 1 != 0,
                        ));
                    }
                    BOOL(1)
                }
            }
            let paths = Self::paths();
            let mut list: Vec<(String, Rect, Rect, bool)> = Vec::new();
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(callback),
                LPARAM(&mut list as *mut _ as isize),
            );
            list.into_iter().map(|(gdi,bounds,work_area,is_primary)|{let id=device_path(&paths, &gdi).cloned().unwrap_or_else(||{eprintln!("No se encontró device path para {gdi}; se usa el nombre GDI, que no es estable.");gdi.clone()});MonitorInfo{id:MonitorId(id),gdi_name:gdi,bounds,work_area,is_primary}}).collect()
        }
    }
    fn get_monitor_for_rect(&self, r: Rect) -> Option<MonitorInfo> {
        unsafe {
            let h = MonitorFromRect(&native_rect(r), MONITOR_DEFAULTTONEAREST);
            if h.is_invalid() {
                return None;
            }
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of_val(&info) as u32;
            if !GetMonitorInfoW(h, &mut info.monitorInfo).as_bool() {
                return None;
            }
            self.get_monitors()
                .into_iter()
                .find(|m| m.gdi_name == utf16(&info.szDevice))
        }
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;
    use ::windows::Win32::System::Time::*;

    #[test]
    fn command_line_buffer_can_hold_every_reported_byte() {
        for length in [1, 2, 3, 100, u16::MAX] {
            let data = command_line_buffer(length);
            assert_eq!(usize::from(length), data.len());
        }
    }

    #[test]
    fn command_line_decoding_ignores_an_incomplete_utf16_unit() {
        assert_eq!("A", decode_command_line(&[65, 0, 255]));
        assert_eq!("", decode_command_line(&[255]));
        assert_eq!("A\0B", decode_command_line(&[65, 0, 0, 0, 66, 0]));
    }

    #[test]
    fn gdi_device_path_lookup_ignores_case() {
        let paths = HashMap::from([(r"\\.\DISPLAY1".into(), "stable".into())]);
        assert_eq!(
            Some(&"stable".to_owned()),
            device_path(&paths, r"\\.\display1")
        );
    }

    #[test]
    fn local_start_ticks_use_dst_at_creation_and_preserve_submilliseconds() {
        // UTC-5 / UTC-4, sin cambiar la zona del equipo.
        let mut zone = DYNAMIC_TIME_ZONE_INFORMATION {
            Bias: 300,
            StandardBias: 0,
            DaylightBias: -60,
            StandardDate: SYSTEMTIME {
                wMonth: 11,
                wDay: 1,
                wDayOfWeek: 0,
                wHour: 2,
                ..Default::default()
            },
            DaylightDate: SYSTEMTIME {
                wMonth: 3,
                wDay: 2,
                wDayOfWeek: 0,
                wHour: 2,
                ..Default::default()
            },
            ..Default::default()
        };
        for (slot, unit) in zone
            .TimeZoneKeyName
            .iter_mut()
            .zip("Eastern Standard Time".encode_utf16())
        {
            *slot = unit;
        }
        for (year, month, offset_hours) in [
            (2026, 1, -5_i64),
            (2026, 7, -4_i64),
            (2006, 3, -5_i64),
            (2007, 3, -4_i64),
        ] {
            let utc = SYSTEMTIME {
                wYear: year,
                wMonth: month,
                wDay: 15,
                wHour: 12,
                wMilliseconds: 123,
                ..Default::default()
            };
            let mut created = FILETIME::default();
            unsafe {
                SystemTimeToFileTime(&utc, &mut created).unwrap();
            }
            created.dwLowDateTime += 4567;
            let raw =
                (((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64) as i64;
            assert_eq!(
                Some(raw + 504911232000000000 + offset_hours * 36_000_000_000),
                local_start_ticks(&created, Some(&zone))
            );
        }
    }
}
