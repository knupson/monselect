use monselect_core::engine::ApplyEntry;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime},
};

const EPOCH_DIFF_TICKS: u64 = 116_444_736_000_000_000;

pub struct ApplyLogFile {
    keep_days: u32,
    log_directory: PathBuf,
    gate: Mutex<()>,
}

impl ApplyLogFile {
    pub fn new(log_directory: impl Into<PathBuf>, keep_days: u32) -> Self {
        Self {
            keep_days,
            log_directory: log_directory.into(),
            gate: Mutex::new(()),
        }
    }

    pub fn write(&self, entry: &ApplyEntry) {
        let line = format_entry_line(entry);
        self.append_line(entry.at, &line);
    }

    pub fn write_note(&self, text: &str) {
        let now = SystemTime::now();
        let line = format_note_line(now, text);
        self.append_line(now, &line);
    }

    pub fn flush(&self) {
        // Cada append escribe sin búfer y cierra el archivo; esperamos al último escritor.
        drop(self.gate.lock().unwrap());
    }

    fn append_line(&self, at: SystemTime, line: &str) {
        let _guard = self.gate.lock().unwrap();
        let path = self.path_for(at);
        if let Err(e) = monselect_core::safe_file::append_line(&path, line) {
            eprintln!("No se pudo escribir el log: {e}");
        }
    }

    pub fn path_for(&self, at: SystemTime) -> PathBuf {
        self.log_directory.join(log_file_name_for(at))
    }

    pub fn log_directory(&self) -> &Path {
        &self.log_directory
    }

    pub fn prune(&self) {
        self.prune_at(SystemTime::now());
    }

    pub fn prune_at(&self, now: SystemTime) {
        if !self.log_directory.exists() {
            return;
        }
        let cutoff = now
            .checked_sub(Duration::from_secs(u64::from(self.keep_days) * 86_400))
            .unwrap_or(UNIX_EPOCH);

        let Ok(entries) = fs::read_dir(&self.log_directory) else {
            return;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !(name.starts_with("monselect-") && name.ends_with(".log")) {
                continue;
            }
            if let Ok(meta) = entry.metadata()
                && let Ok(modified) = meta.modified()
                && modified < cutoff
                && let Err(e) = monselect_core::safe_file::remove_file(&path)
            {
                eprintln!("No se pudo eliminar el log vencido: {e}");
            }
        }
    }
}

pub fn format_entry_line(entry: &ApplyEntry) -> String {
    format!(
        "{}\t{:?}\t{}\t{}\t{}\t{}\t{}",
        format_iso8601_roundtrip(entry.at),
        entry.result,
        entry.rule_name.as_deref().unwrap_or("-"),
        entry.attempts,
        hex_handle(entry.handle),
        one_line(&entry.title),
        one_line(entry.detail.as_deref().unwrap_or("-"))
    )
}

pub fn format_note_line(at: SystemTime, text: &str) -> String {
    format!(
        "{}\tNote\t-\t0\t-\t\t{}",
        format_iso8601_roundtrip(at),
        one_line(text)
    )
}

pub fn hex_handle(handle: isize) -> String {
    format!("0x{:X}", handle)
}

pub fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\t' | '\r' | '\n' => ' ',
            other => other,
        })
        .collect()
}

pub fn log_file_name_for(at: SystemTime) -> String {
    let (local_st, _, _) = to_local_system_time(at);
    format!(
        "monselect-{:04}-{:02}-{:02}.log",
        local_st.wYear, local_st.wMonth, local_st.wDay
    )
}

pub fn format_iso8601_roundtrip(at: SystemTime) -> String {
    let (local_st, frac_7, offset_minutes) = to_local_system_time(at);
    let sign = if offset_minutes >= 0 { '+' } else { '-' };
    let abs_min = offset_minutes.unsigned_abs();
    let off_h = abs_min / 60;
    let off_m = abs_min % 60;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:07}{}{:02}:{:02}",
        local_st.wYear,
        local_st.wMonth,
        local_st.wDay,
        local_st.wHour,
        local_st.wMinute,
        local_st.wSecond,
        frac_7,
        sign,
        off_h,
        off_m
    )
}

fn to_local_system_time(at: SystemTime) -> (SYSTEMTIME, u64, i64) {
    let dur = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let total_ticks = EPOCH_DIFF_TICKS
        .saturating_add(dur.as_secs().saturating_mul(10_000_000))
        .saturating_add(u64::from(dur.subsec_nanos() / 100));
    let frac_7 = total_ticks % 10_000_000;
    let utc_ft = FILETIME {
        dwLowDateTime: total_ticks as u32,
        dwHighDateTime: (total_ticks >> 32) as u32,
    };
    let mut utc_st = SYSTEMTIME::default();
    let mut local_st = SYSTEMTIME::default();
    let mut utc_ft_sec = FILETIME::default();
    let mut local_ft_sec = FILETIME::default();
    unsafe {
        let _ = FileTimeToSystemTime(&utc_ft, &mut utc_st);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc_st, &mut local_st);
        let _ = SystemTimeToFileTime(&utc_st, &mut utc_ft_sec);
        let _ = SystemTimeToFileTime(&local_st, &mut local_ft_sec);
    }
    let utc_sec_ticks =
        ((u64::from(utc_ft_sec.dwHighDateTime) << 32) | u64::from(utc_ft_sec.dwLowDateTime)) as i64;
    let local_sec_ticks = ((u64::from(local_ft_sec.dwHighDateTime) << 32)
        | u64::from(local_ft_sec.dwLowDateTime)) as i64;
    let offset_minutes = (local_sec_ticks - utc_sec_ticks) / 600_000_000;
    (local_st, frac_7, offset_minutes)
}
