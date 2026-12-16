//! Select the existing UPower critical action at service start, before
//! the user session. Never change the administrator's configuration.
use std::path::Path;
use tillyos::error::Result;
use tillyos::fsutil;

fn policy(source: &str) -> String {
    let mut output = String::new();
    let mut section = false;
    for line in source.lines() {
        if line.trim_start().starts_with('[') {
            section = line.trim() == "[UPower]";
        }
        let adjusted = match line.trim() {
            "CriticalPowerAction=HybridSleep" if section => "CriticalPowerAction=PowerOff",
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
    let dir = Path::new("/run/tillyos-upower");
    fsutil::replace_file(&dir.join("UPower.conf"), policy(&source))?;
    fsutil::replace_file(
        &dir.join("policy.env"),
        "UPOWER_CONF_FILE_NAME=/run/tillyos-upower/UPower.conf\n",
    )
}

#[cfg(test)]
mod tests {
    use super::policy;

    #[test]
    fn magneton_requests_shutdown_at_two_percent() {
        let source = "[UPower]\nUsePercentageForPolicy=true\nPercentageLow=20.0\nPercentageCritical=5.0\nPercentageAction=2.0\nCriticalPowerAction=HybridSleep\n";
        let expected = "[UPower]\nUsePercentageForPolicy=true\nPercentageLow=10.0\nPercentageCritical=5.0\nPercentageAction=2.0\nCriticalPowerAction=PowerOff\n";
        assert_eq!(policy(source), expected);
        assert_eq!(policy(expected), expected);
    }

    #[test]
    fn preserves_custom_actions_thresholds_and_other_sections() {
        let custom = "[UPower]\nPercentageLow=14.0\nPercentageAction=3.0\nCriticalPowerAction=Hibernate\n[Other]\nCriticalPowerAction=HybridSleep\n";
        assert_eq!(policy(custom), custom);
    }
}
