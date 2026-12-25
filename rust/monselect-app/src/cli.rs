#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppCommand {
    InstallAutostart,
    UninstallAutostart,
    ApplyNow,
    Diagnose,
    Resident { open_gui: bool },
}

pub fn parse_args<I, S>(args: I) -> AppCommand
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let list: Vec<String> = args.into_iter().map(|s| s.as_ref().to_owned()).collect();
    if list.iter().any(|a| a == "--install-autostart") {
        return AppCommand::InstallAutostart;
    }
    if list.iter().any(|a| a == "--uninstall-autostart") {
        return AppCommand::UninstallAutostart;
    }
    if list.iter().any(|a| a == "--apply-now") {
        return AppCommand::ApplyNow;
    }
    if list.iter().any(|a| a == "--diagnose") {
        return AppCommand::Diagnose;
    }
    AppCommand::Resident {
        open_gui: list.iter().any(|a| a == "--gui"),
    }
}
