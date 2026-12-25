use std::{
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
};

pub const TASK_NAME: &str = "MonSelect";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn install_arguments(exe: &Path) -> String {
    format!(
        "/Create /TN {TASK_NAME} /TR \"\\\"{}\\\"\" /SC ONLOGON /RL HIGHEST /F",
        exe.display()
    )
}

pub fn uninstall_arguments() -> String {
    format!("/Delete /TN {TASK_NAME} /F")
}

pub fn install() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    run(&install_arguments(&exe))
}

pub fn uninstall() -> bool {
    run(&uninstall_arguments())
}

fn run(arguments: &str) -> bool {
    let mut cmd = Command::new("schtasks.exe");
    cmd.raw_arg(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let Ok(output) = cmd.output() else {
        return false;
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        eprintln!("{stderr}");
    }

    output.status.success()
}
