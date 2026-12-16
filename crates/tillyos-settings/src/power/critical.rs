//! Select the existing UPower critical action at service start, before
//! the user session. Never change the administrator's configuration.
use std::path::Path;
use tillyos::error::Result;
use tillyos::fsutil;
use tillyos::process::Cmd;

// logind checks image support, but cannot predict a driver failure
// while restoring the image. Magneton's mtu3 aborts restore with EBUSY (#97).
fn can_restore(logind: bool, mtu3: bool) -> bool {
    logind && !mtu3
}

fn policy(source: &str, hibernate: bool) -> String {
    let mut output = String::new();
    let mut section = false;
    for line in source.lines() {
        if line.trim_start().starts_with('[') {
            section = line.trim() == "[UPower]";
        }
        let adjusted = match line.trim() {
            "CriticalPowerAction=HybridSleep" if section && hibernate => {
                "CriticalPowerAction=Hibernate"
            }
            "PercentageLow=20.0" if section => "PercentageLow=10.0",
            _ => line,
        };
        output.push_str(adjusted);
        output.push('\n');
    }
    output
}

pub(crate) fn prepare() -> Result<()> {
    let compatible = std::fs::read("/sys/firmware/devicetree/base/compatible").unwrap_or_default();
    if !compatible
        .split(|b| *b == 0)
        .any(|board| board == b"google,steelix")
    {
        return Ok(());
    }
    let source = fsutil::read_text(Path::new("/etc/UPower/UPower.conf"))?;
    let logind = Cmd::new("busctl")
        .args([
            "--timeout=3s",
            "call",
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "CanHibernate",
        ])
        .text()
        .is_ok_and(|answer| answer.trim() == "s \"yes\"");
    let hibernate = can_restore(logind, Path::new("/sys/bus/platform/drivers/mtu3").exists());
    let dir = Path::new("/run/tillyos-upower");
    fsutil::replace_file(&dir.join("UPower.conf"), policy(&source, hibernate))?;
    fsutil::replace_file(
        &dir.join("policy.env"),
        "UPOWER_CONF_FILE_NAME=/run/tillyos-upower/UPower.conf\n",
    )
}

#[cfg(test)]
mod tests {
    use super::{can_restore, policy};

    #[test]
    fn mtu3_vetoes_hibernation_even_when_logind_allows_it() {
        assert!(!can_restore(true, true));
        assert!(!can_restore(false, false));
        assert!(can_restore(true, false));
    }

    #[test]
    fn hibernation_is_preferred_only_when_available() {
        let source =
            "[UPower]\nPercentageLow=20.0\nPercentageAction=2.0\nCriticalPowerAction=HybridSleep\n";
        assert_eq!(
            policy(source, true),
            "[UPower]\nPercentageLow=10.0\nPercentageAction=2.0\nCriticalPowerAction=Hibernate\n"
        );
        assert_eq!(policy(source, false), source.replace("20.0", "10.0"));
        let custom = "[UPower]\nPercentageLow=14.0\nCriticalPowerAction=PowerOff\n";
        assert_eq!(policy(custom, true), custom);
    }
}
