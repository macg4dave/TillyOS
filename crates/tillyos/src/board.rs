//! Magneton identification by root device-tree compatible.

/// One authoritative list used by all Rust diagnostics and validation.
const COMPATIBLES: &str =
    include_str!("../../../systems/chromebook_corsola/magneton-compatibles.txt");

pub fn magneton_compatibles() -> impl Iterator<Item = &'static str> {
    COMPATIBLES
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// True if any root compatible exactly names a Magneton SKU.
pub fn is_magneton<'a>(compatibles: impl IntoIterator<Item = &'a str>) -> bool {
    let known: Vec<_> = magneton_compatibles().collect();
    compatibles.into_iter().any(|c| known.contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magneton_skus_accepted_other_boards_rejected() {
        for sku in 393216..=393221 {
            let sku = format!("google,steelix-sku{sku}");
            assert!(is_magneton([
                sku.as_str(),
                "google,steelix",
                "mediatek,mt8186"
            ]));
        }
        for other in [
            "google,steelix-sku131072",
            "google,steelix",
            "mediatek,mt8186",
            "google,steelix-sku393221-extra",
            "google,corsola",
        ] {
            assert!(!is_magneton([other]), "{other} accepted");
        }
    }
}
