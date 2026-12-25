use crate::recording::Call;
use std::fmt::Write;

pub fn quote(value: Option<&str>) -> String {
    let Some(value) = value else {
        return "null".into();
    };
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            '\0'..='\u{1f}' => {
                write!(out, "\\u{:04x}", ch as u32).unwrap();
            }
            ch if ch as u32 > 0xffff => {
                let n = ch as u32 - 0x10000;
                write!(
                    out,
                    "\\u{:04x}\\u{:04x}",
                    0xd800 + (n >> 10),
                    0xdc00 + (n & 1023)
                )
                .unwrap();
            }
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}
pub fn render(
    hwnd: isize,
    exe: Option<&str>,
    class: &str,
    rule: Option<&str>,
    calls: &[Call],
    reason: &str,
) -> String {
    let calls = calls
        .iter()
        .map(|c| format!(r#"{{"op":{},"args":{}}}"#, quote(Some(c.op)), c.args))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"hwnd":"0x{:x}","exe":{},"class":{},"rule":{},"calls":[{}],"skip_reason":{}}}"#,
        hwnd as usize,
        quote(exe),
        quote(Some(class)),
        quote(rule),
        calls,
        quote(Some(reason))
    )
}
