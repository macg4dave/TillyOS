//! Magneton device trees with calibrated temperature sensors and MediaTek's
//! MT8186 thermal limits, built for each kernel in `/boot/dtbs/VERSION`.
//!
//! depthcharge-tools prefers `/boot/dtbs/VERSION` to
//! `/usr/lib/linux-image-VERSION`, so the kernel's own files stay untouched.
//! The MediaTek DTBs are copied and only Magneton's (google,steelix
//! sku393216-8) change:
//!
//! - The five CPU thermal zones get the power allocator settings MediaTek
//!   proposed for MT8186 (Nicolas Pitre, "arm64: dts: mediatek: mt8186: add
//!   thermal management", linux-mediatek, April 2025): a 58 °C switch-on
//!   trip, an 82 °C control trip, a 103 °C critical trip and 1500 mW
//!   sustainable power. With the upstream 85/95/100 °C trips, step_wise
//!   releases all throttling at once below 83 °C and the A76 cores reach the
//!   critical trip under sustained load.
//! - LVTS and SVS read thermal calibration from the efuse block at 0x1bc.
//!   The upstream cells (0x1cc, 0x2f8) miss it, so every sensor runs on
//!   default calibration. This is applied only when the machine's efuse
//!   holds a valid block there. The installer has no efuse driver, so a
//!   fresh installation is calibrated on its first boot (see
//!   `kernel/tillyos-magneton-dtb.service`).
//!
//! Evidence: <https://github.com/macg4dave/TillyOS/issues/101>.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result, ensure};
use crate::fdt::{Fdt, Node};

/// Marks a `/boot/dtbs/VERSION` directory this module built.
pub const STAMP: &str = ".tillyos-magneton-dtb";
const EFUSE: &str = "/soc/efuse@11cb0000";
const EFUSE_NODE: &str = "efuse@11cb0000";
const LVTS: &str = "/soc/thermal-sensor@1100b000";
const SVS: &str = "/soc/svs@1100bc00";
const BLOCK_OFFSET: usize = 0x1bc;
const BLOCK_LEN: usize = 40;
const ZONES: [&str; 5] = [
    "cpu-little0",
    "cpu-little1",
    "cpu-little2",
    "cpu-big0",
    "cpu-big1",
];
/// Byte offsets of each LVTS sensor's 24-bit count within the block, least
/// significant first, as in Linux `lvts_thermal.c` (`mt8186_lvts_data_ctrl`).
const SENSOR_OFFSETS: [[usize; 3]; 9] = [
    [5, 6, 7],
    [10, 11, 4],
    [15, 8, 9],
    [12, 13, 14],
    [22, 23, 16],
    [27, 20, 21],
    [29, 30, 31],
    [34, 35, 28],
    [39, 32, 33],
];

/// What [`build`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The kernel has no Magneton device trees; nothing was written.
    NoMagneton,
    /// `/boot/dtbs/VERSION` already held exactly this result.
    Unchanged,
    /// `/boot/dtbs/VERSION` was written or replaced.
    Updated,
    /// `/boot/dtbs/VERSION` exists but was not made by TillyOS; left alone.
    Foreign,
}

/// Whether a 40-byte block holds a programmed golden temperature and a
/// plausible count for all nine sensors (the drivers' default is 19000).
pub fn valid_calibration(block: &[u8]) -> bool {
    let byte = |i: usize| block.get(i).copied().map(u32::from);
    block.len() == BLOCK_LEN
        && byte(3).is_some_and(|golden| (1..62).contains(&golden))
        && SENSOR_OFFSETS
            .iter()
            .all(|[a, b, c]| match (byte(*a), byte(*b), byte(*c)) {
                (Some(a), Some(b), Some(c)) => (15_000..=25_000).contains(&(a | b << 8 | c << 16)),
                _ => false,
            })
}

/// The valid calibration block from this machine's MT8186 efuse, if any.
/// `root` is `/` outside tests.
pub fn read_calibration(root: &Path) -> Option<Vec<u8>> {
    let devices = fs::read_dir(root.join("sys/bus/nvmem/devices")).ok()?;
    for entry in devices.flatten() {
        let device = entry.path();
        let Ok(node) = fs::canonicalize(device.join("of_node")) else {
            continue;
        };
        if node.file_name().is_some_and(|name| name == EFUSE_NODE) {
            let data = fs::read(device.join("nvmem")).ok()?;
            let block = data.get(BLOCK_OFFSET..BLOCK_OFFSET + BLOCK_LEN)?;
            return valid_calibration(block).then(|| block.to_vec());
        }
    }
    None
}

fn be_cells(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

#[cfg(test)]
fn cells(value: &[u8]) -> Vec<u32> {
    value
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_be_bytes)
        .collect()
}

fn cell(node: &Node, name: &str) -> Option<u32> {
    Some(u32::from_be_bytes(node.prop(name)?.try_into().ok()?))
}

fn cell_pair(node: &Node, name: &str) -> Option<[u32; 2]> {
    let ([a, b], []) = node.prop(name)?.as_chunks::<4>() else {
        return None;
    };
    Some([u32::from_be_bytes(*a), u32::from_be_bytes(*b)])
}

fn phandle(node: &Node) -> Option<u32> {
    cell(node, "phandle").or_else(|| cell(node, "linux,phandle"))
}

fn allocate_phandle(last: &mut u32) -> Result<u32> {
    ensure(*last < u32::MAX - 1, || {
        "no usable device tree phandle left".into()
    })?;
    *last += 1;
    Ok(*last)
}

fn max_phandle(node: &Node) -> u32 {
    let own = ["phandle", "linux,phandle"]
        .iter()
        .filter_map(|name| cell(node, name))
        .max()
        .unwrap_or(0);
    node.children.iter().map(max_phandle).fold(own, u32::max)
}

fn require_mut<'a>(fdt: &'a mut Fdt, path: &str) -> Result<&'a mut Node> {
    fdt.node_mut(path)
        .ok_or_else(|| Error::invalid(format!("device tree node {path} missing")))
}

/// Apply MediaTek's thermal limits to every CPU zone that still has the
/// upstream trips. Returns notes about zones left unchanged.
pub fn patch_thermal(fdt: &mut Fdt) -> Result<Vec<String>> {
    configure_thermal(fdt, 103_000)
}

/// The installer lacks per-device calibration. Keep Debian's original
/// critical shutdown temperature while enabling the earlier passive trips.
pub fn prepare_installer_trees(dir: &Path) -> Result<()> {
    let mut count = 0;
    for entry in fs::read_dir(dir).at(dir)? {
        let entry = entry.at(dir)?;
        if !is_magneton(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let path = entry.path();
        let mut tree = Fdt::parse(&fs::read(&path).at(&path)?)?;
        let notes = configure_thermal(&mut tree, 100_000)?;
        ensure(notes.is_empty(), || {
            format!("{}: {notes:?}", path.display())
        })?;
        let bytes = tree.to_bytes()?;
        ensure(Fdt::parse(&bytes)? == tree, || {
            "installer DTB failed readback".into()
        })?;
        fs::write(&path, bytes).at(&path)?;
        count += 1;
    }
    ensure(count == 3, || {
        format!("expected three Magneton installer trees, found {count}")
    })
}

fn configure_thermal(fdt: &mut Fdt, critical: u32) -> Result<Vec<String>> {
    let mut notes = Vec::new();
    let mut last = max_phandle(&fdt.root);
    for zone in ZONES {
        let z = format!("/thermal-zones/{zone}-thermal");
        let temperature = |trip: &str| {
            fdt.node(&format!("{z}/trips/{trip}"))
                .and_then(|n| cell(n, "temperature"))
        };
        let upstream = temperature("trip-alert0") == Some(85_000)
            && temperature("trip-alert1") == Some(95_000)
            && temperature("trip-crit") == Some(100_000)
            && fdt.node(&format!("{z}/cooling-maps/map0")).is_some();
        if !upstream {
            notes.push(format!(
                "{zone} does not have the upstream trips; unchanged"
            ));
            continue;
        }
        let alert1 = require_mut(fdt, &format!("{z}/trips/trip-alert1"))?;
        let handle = match phandle(alert1) {
            Some(handle) => handle,
            None => {
                let handle = allocate_phandle(&mut last)?;
                alert1.set_prop("phandle", be_cells(&[handle]));
                handle
            }
        };
        alert1.set_prop("temperature", be_cells(&[82_000]));
        alert1.set_prop("type", b"passive\0".to_vec());
        require_mut(fdt, &format!("{z}/trips/trip-alert0"))?
            .set_prop("temperature", be_cells(&[58_000]));
        require_mut(fdt, &format!("{z}/trips/trip-crit"))?
            .set_prop("temperature", be_cells(&[critical]));
        require_mut(fdt, &format!("{z}/cooling-maps/map0"))?.set_prop("trip", be_cells(&[handle]));
        require_mut(fdt, &z)?.set_prop("sustainable-power", be_cells(&[1500]));
    }
    Ok(notes)
}

/// Point LVTS, and SVS's thermal golden temperature, at the efuse block at
/// 0x1bc. Returns false, changing nothing, if the tree does not use the
/// upstream cells.
pub fn patch_calibration(fdt: &mut Fdt) -> Result<bool> {
    let upstream = |name: &str, offset| {
        let node = fdt.node(&format!("{EFUSE}/{name}"))?;
        if cell_pair(node, "reg")? != [offset, 0x14] {
            return None;
        }
        phandle(node)
    };
    let (Some(first), Some(second)) = (
        upstream("lvts1-calib@1cc", 0x1cc),
        upstream("lvts2-calib@2f8", 0x2f8),
    ) else {
        return Ok(false);
    };
    if fdt.node(LVTS).and_then(|n| cell_pair(n, "nvmem-cells")) != Some([first, second])
        || fdt.node(&format!("{EFUSE}/lvts1-calib@1bc")).is_some()
        || fdt.node(&format!("{EFUSE}/lvts2-calib@1d0")).is_some()
    {
        return Ok(false);
    }
    let mut last = max_phandle(&fdt.root);
    let one = allocate_phandle(&mut last)?;
    let two = allocate_phandle(&mut last)?;
    let efuse = require_mut(fdt, EFUSE)?;
    for (name, reg, handle) in [
        ("lvts1-calib@1bc", 0x1bc, one),
        ("lvts2-calib@1d0", 0x1d0, two),
    ] {
        efuse.children.push(Node {
            name: name.into(),
            props: vec![
                ("reg".into(), be_cells(&[reg, 0x14])),
                ("phandle".into(), be_cells(&[handle])),
            ],
            children: vec![],
        });
    }
    require_mut(fdt, LVTS)?.set_prop("nvmem-cells", be_cells(&[one, two]));
    if let Some(svs) = fdt.node_mut(SVS)
        && svs.prop_strings("nvmem-cell-names") == ["svs-calibration-data", "t-calibration-data"]
        && let Some([own, thermal]) = cell_pair(svs, "nvmem-cells")
        && thermal == first
    {
        svs.set_prop("nvmem-cells", be_cells(&[own, one]));
    }
    Ok(true)
}

fn is_magneton(name: &str) -> bool {
    name.starts_with("mt8186-corsola-magneton-sku") && name.ends_with(".dtb")
}

/// Files under a `/boot/dtbs/VERSION` directory, relative to it and sorted:
/// `None` for a directory, the contents for a file.
type Listing = Vec<(PathBuf, Option<Vec<u8>>)>;

/// The patched copy of the kernel's `mediatek` directory, in memory.
fn wanted(
    from: &Path,
    relative: &Path,
    calibrate: bool,
    notes: &mut Vec<String>,
    out: &mut Listing,
) -> Result<()> {
    out.push((relative.to_path_buf(), None));
    for entry in fs::read_dir(from).at(from)? {
        let entry = entry.at(from)?;
        let source = entry.path();
        let target = relative.join(entry.file_name());
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().at(&source)?.is_dir() {
            wanted(&source, &target, calibrate, notes, out)?;
        } else if is_magneton(&name) {
            let mut fdt = Fdt::parse(&fs::read(&source).at(&source)?)?;
            notes.extend(
                patch_thermal(&mut fdt)?
                    .into_iter()
                    .map(|note| format!("{name}: {note}")),
            );
            if calibrate && !patch_calibration(&mut fdt)? {
                notes.push(format!(
                    "{name} does not use the upstream LVTS cells; calibration unchanged"
                ));
            }
            let bytes = fdt.to_bytes()?;
            ensure(Fdt::parse(&bytes)? == fdt, || {
                format!("{name}: the patched device tree does not read back")
            })?;
            out.push((target, Some(bytes)));
        } else {
            out.push((target, Some(fs::read(&source).at(&source)?)));
        }
    }
    Ok(())
}

fn listing(dir: &Path) -> Option<Listing> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in fs::read_dir(&current).ok()? {
            let path = entry.ok()?.path();
            let relative = path.strip_prefix(dir).ok()?.to_path_buf();
            if path.is_dir() {
                out.push((relative, None));
                stack.push(path);
            } else {
                out.push((relative, Some(fs::read(&path).ok()?)));
            }
        }
    }
    out.sort();
    Some(out)
}

fn write_listing(dir: &Path, files: &Listing) -> Result<()> {
    fs::create_dir_all(dir).at(dir)?;
    for (relative, contents) in files {
        let path = dir.join(relative);
        match contents {
            None => fs::create_dir_all(&path).at(&path)?,
            Some(bytes) => fs::write(&path, bytes).at(&path)?,
        }
    }
    Ok(())
}

fn check_version(version: &str) -> Result<()> {
    ensure(
        !version.is_empty() && !version.starts_with(['.', '-']) && !version.contains(['/', '\\']),
        || format!("invalid kernel version {version:?}"),
    )
}

/// Build `/boot/dtbs/VERSION` under `root` (`/` outside tests). Returns the
/// outcome and notes about anything left unchanged, for the system log.
/// Nothing is written when the directory already holds the result.
pub fn build(root: &Path, version: &str) -> Result<(Outcome, Vec<String>)> {
    check_version(version)?;
    let source = root.join(format!("usr/lib/linux-image-{version}/mediatek"));
    let has_magneton = fs::read_dir(&source).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| is_magneton(&e.file_name().to_string_lossy()))
    });
    if !has_magneton {
        return Ok((Outcome::NoMagneton, Vec::new()));
    }

    let dtbs = root.join("boot/dtbs");
    let out = dtbs.join(version);
    let staging = dtbs.join(format!(".{version}.new"));
    let old = dtbs.join(format!(".{version}.old"));
    // An interrupted run may have left either; `.old` is the previous result.
    if staging.exists() {
        fs::remove_dir_all(&staging).at(&staging)?;
    }
    if old.exists() {
        if out.exists() {
            fs::remove_dir_all(&old).at(&old)?;
        } else {
            fs::rename(&old, &out).at(&old)?;
        }
    }

    let mut notes = Vec::new();
    let calibrate = read_calibration(root).is_some();
    if !calibrate {
        notes.push("no valid LVTS calibration at efuse 0x1bc; sensor calibration unchanged".into());
    }
    let mut files = vec![(PathBuf::from(STAMP), Some(Vec::new()))];
    wanted(
        &source,
        Path::new("mediatek"),
        calibrate,
        &mut notes,
        &mut files,
    )?;
    files.sort();

    if out.exists() {
        if !out.join(STAMP).exists() {
            notes.push(format!(
                "{} was not made by TillyOS; left alone",
                out.display()
            ));
            return Ok((Outcome::Foreign, notes));
        }
        if listing(&out).as_ref() == Some(&files) {
            return Ok((Outcome::Unchanged, notes));
        }
    }
    if let Err(error) = write_listing(&staging, &files) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if out.exists() {
        fs::rename(&out, &old).at(&out)?;
    }
    if let Err(error) = fs::rename(&staging, &out).at(&staging) {
        let _ = fs::rename(&old, &out);
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    // The new tree is in place; a leftover `.old` is removed on the next run.
    if old.exists()
        && let Err(error) = fs::remove_dir_all(&old)
    {
        notes.push(format!("could not remove {}: {error}", old.display()));
    }
    Ok((Outcome::Updated, notes))
}

/// [`build`] for every kernel in `usr/lib/linux-image-*` under `root`. A
/// kernel whose build fails falls back to its own device trees. Returns
/// whether any `/boot/dtbs` directory changed, and notes for the system log.
pub fn build_all(root: &Path) -> Result<(bool, Vec<String>)> {
    let lib = root.join("usr/lib");
    let mut versions: Vec<String> = fs::read_dir(&lib)
        .at(&lib)?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.strip_prefix("linux-image-").map(str::to_owned)
        })
        .collect();
    versions.sort();
    let mut changed = false;
    let mut notes = Vec::new();
    for version in versions {
        match build(root, &version) {
            Ok((outcome, more)) => {
                changed |= outcome == Outcome::Updated;
                notes.extend(more.into_iter().map(|note| format!("{version}: {note}")));
            }
            Err(error) => {
                notes.push(format!(
                    "{version}: {error}; using the kernel's device trees"
                ));
                changed |= remove(root, &version).unwrap_or(false);
            }
        }
    }
    Ok((changed, notes))
}

/// Remove `/boot/dtbs/VERSION` under `root` if this module built it.
pub fn remove(root: &Path, version: &str) -> Result<bool> {
    check_version(version)?;
    let dtbs = root.join("boot/dtbs");
    let out = dtbs.join(version);
    if !out.join(STAMP).exists() {
        return Ok(false);
    }
    fs::remove_dir_all(&out).at(&out)?;
    let _ = fs::remove_dir(&dtbs);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::TempDir;

    const VERSION: &str = "7.3.4+deb13-arm64";
    /// The block read at efuse 0x1bc on the owner's Magneton (issue #101).
    const BLOCK: [u32; 10] = [
        0x3c00_0000,
        0x004b_8200,
        0x4b6c_004b,
        0x9000_4b97,
        0x0013_9b00,
        0x4bdf_004b,
        0xba00_13be,
        0x004b_8c00,
        0x4b75_004b,
        0x7800_138c,
    ];

    fn block(words: [u32; 10]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn node(name: &str, props: Vec<(&str, Vec<u8>)>, children: Vec<Node>) -> Node {
        Node {
            name: name.into(),
            props: props.into_iter().map(|(n, v)| (n.into(), v)).collect(),
            children,
        }
    }

    fn u(v: &[u32]) -> Vec<u8> {
        be_cells(v)
    }

    fn zone(name: &str, alert0: u32) -> Node {
        node(
            &format!("{name}-thermal"),
            vec![("polling-delay", u(&[1000]))],
            vec![
                node(
                    "trips",
                    vec![],
                    vec![
                        node(
                            "trip-alert0",
                            vec![
                                ("temperature", u(&[85_000])),
                                ("type", b"passive\0".to_vec()),
                                ("phandle", u(&[alert0])),
                            ],
                            vec![],
                        ),
                        node(
                            "trip-alert1",
                            vec![("temperature", u(&[95_000])), ("type", b"hot\0".to_vec())],
                            vec![],
                        ),
                        node("trip-crit", vec![("temperature", u(&[100_000]))], vec![]),
                    ],
                ),
                node(
                    "cooling-maps",
                    vec![],
                    vec![node("map0", vec![("trip", u(&[alert0]))], vec![])],
                ),
            ],
        )
    }

    /// An MT8186 Magneton-like tree with the upstream LVTS cells and trips.
    fn fixture() -> Fdt {
        let zones = ZONES
            .iter()
            .zip(0x20u32..)
            .map(|(z, handle)| zone(z, handle))
            .collect();
        let efuse = node(
            EFUSE_NODE,
            vec![],
            vec![
                node(
                    "lvts1-calib@1cc",
                    vec![("reg", u(&[0x1cc, 0x14])), ("phandle", u(&[0x10]))],
                    vec![],
                ),
                node(
                    "lvts2-calib@2f8",
                    vec![("reg", u(&[0x2f8, 0x14])), ("phandle", u(&[0x11]))],
                    vec![],
                ),
                node(
                    "calib@550",
                    vec![("reg", u(&[0x550, 0x50])), ("phandle", u(&[0x12]))],
                    vec![],
                ),
            ],
        );
        let soc = node(
            "soc",
            vec![],
            vec![
                efuse,
                node(
                    "thermal-sensor@1100b000",
                    vec![("nvmem-cells", u(&[0x10, 0x11]))],
                    vec![],
                ),
                node(
                    "svs@1100bc00",
                    vec![
                        ("nvmem-cells", u(&[0x12, 0x10])),
                        (
                            "nvmem-cell-names",
                            b"svs-calibration-data\0t-calibration-data\0".to_vec(),
                        ),
                    ],
                    vec![],
                ),
            ],
        );
        Fdt {
            boot_cpuid: 0,
            reservations: vec![],
            root: node(
                "",
                vec![(
                    "compatible",
                    b"google,steelix-sku393218\0google,steelix\0".to_vec(),
                )],
                vec![soc, node("thermal-zones", vec![], zones)],
            ),
        }
    }

    fn get(fdt: &Fdt, path: &str, prop: &str) -> Vec<u32> {
        fdt.node(path)
            .and_then(|n| n.prop(prop))
            .map(cells)
            .unwrap_or_default()
    }

    fn assert_thermal(fdt: &Fdt) {
        for zone in ZONES {
            let z = format!("/thermal-zones/{zone}-thermal");
            assert_eq!(get(fdt, &z, "sustainable-power"), [1500]);
            assert_eq!(
                get(fdt, &format!("{z}/trips/trip-alert0"), "temperature"),
                [58_000]
            );
            assert_eq!(
                get(fdt, &format!("{z}/trips/trip-alert1"), "temperature"),
                [82_000]
            );
            assert_eq!(
                fdt.node(&format!("{z}/trips/trip-alert1"))
                    .and_then(|n| n.prop_str("type")),
                Some("passive")
            );
            assert_eq!(
                get(fdt, &format!("{z}/trips/trip-crit"), "temperature"),
                [103_000]
            );
            assert_eq!(
                get(fdt, &format!("{z}/cooling-maps/map0"), "trip"),
                get(fdt, &format!("{z}/trips/trip-alert1"), "phandle"),
                "{zone}: the cooling map must use the control trip"
            );
        }
    }

    fn phandles(node: &Node, out: &mut Vec<u32>) {
        out.extend(cell(node, "phandle"));
        for child in &node.children {
            phandles(child, out);
        }
    }

    #[test]
    fn calibration_block_from_magneton_is_valid_and_damaged_blocks_are_not() {
        assert!(valid_calibration(&block(BLOCK)));
        let mut no_golden = BLOCK;
        no_golden[0] = 0;
        assert!(!valid_calibration(&block(no_golden)));
        let mut golden_too_high = BLOCK;
        golden_too_high[0] = 0x3e00_0000;
        assert!(!valid_calibration(&block(golden_too_high)));
        let mut zero_count = BLOCK;
        zero_count[1] = 0;
        assert!(!valid_calibration(&block(zero_count)));
        assert!(!valid_calibration(&block(BLOCK)[..39]));
        assert!(!valid_calibration(&[0; 40]));
    }

    #[test]
    fn installer_keeps_the_original_critical_trip() -> Result<()> {
        let dir = TempDir::new("tillyos-installer-dtb-")?;
        assert!(prepare_installer_trees(dir.path()).is_err());
        for sku in 393216..=393218 {
            let file = dir
                .path()
                .join(format!("mt8186-corsola-magneton-sku{sku}.dtb"));
            fs::write(&file, fixture().to_bytes()?).at(&file)?;
        }
        prepare_installer_trees(dir.path())?;
        let file = dir.path().join("mt8186-corsola-magneton-sku393216.dtb");
        let tree = Fdt::parse(&fs::read(&file).at(&file)?)?;
        for zone in ZONES {
            let path = format!("/thermal-zones/{zone}-thermal/trips");
            assert_eq!(
                get(&tree, &format!("{path}/trip-crit"), "temperature"),
                [100_000]
            );
            assert_eq!(
                get(&tree, &format!("{path}/trip-alert1"), "temperature"),
                [82_000]
            );
        }
        Ok(())
    }

    #[test]
    fn calibration_preserves_custom_cells_and_references() -> Result<()> {
        for case in ["different-reg", "custom-reference", "existing-destination"] {
            let mut tree = fixture();
            match case {
                "different-reg" => require_mut(&mut tree, &format!("{EFUSE}/lvts2-calib@2f8"))?
                    .set_prop("reg", be_cells(&[0x2f8, 0x10])),
                "custom-reference" => {
                    require_mut(&mut tree, LVTS)?.set_prop("nvmem-cells", be_cells(&[0x10, 0x12]))
                }
                _ => require_mut(&mut tree, EFUSE)?.children.push(node(
                    "lvts2-calib@1d0",
                    vec![],
                    vec![],
                )),
            }
            let before = tree.clone();
            assert!(!patch_calibration(&mut tree)?, "{case}");
            assert_eq!(tree, before);
        }
        let mut tree = fixture();
        require_mut(&mut tree, SVS)?.set_prop("nvmem-cells", be_cells(&[0x12, 0x11]));
        assert!(patch_calibration(&mut tree)?);
        assert_eq!(get(&tree, SVS, "nvmem-cells"), [0x12, 0x11]);
        Ok(())
    }

    #[test]
    fn thermal_map_reuses_legacy_handle_and_allocation_never_wraps() -> Result<()> {
        let mut tree = fixture();
        let zone = format!("/thermal-zones/{}-thermal", ZONES[0]);
        require_mut(&mut tree, &format!("{zone}/trips/trip-alert1"))?
            .set_prop("linux,phandle", be_cells(&[0x80]));
        configure_thermal(&mut tree, 100_000)?;
        assert_eq!(
            get(&tree, &format!("{zone}/cooling-maps/map0"), "trip"),
            [0x80]
        );

        let mut full = fixture();
        full.root.set_prop("phandle", be_cells(&[u32::MAX - 2]));
        let before = full.clone();
        assert!(patch_calibration(&mut full).is_err());
        assert_eq!(full, before);
        Ok(())
    }

    #[test]
    fn patches_thermal_zones_and_calibration_cells() -> Result<()> {
        let mut fdt = fixture();
        assert!(patch_thermal(&mut fdt)?.is_empty());
        assert!(patch_calibration(&mut fdt)?);
        assert_thermal(&fdt);
        assert_eq!(
            get(&fdt, &format!("{EFUSE}/lvts1-calib@1bc"), "reg"),
            [0x1bc, 0x14]
        );
        assert_eq!(
            get(&fdt, &format!("{EFUSE}/lvts2-calib@1d0"), "reg"),
            [0x1d0, 0x14]
        );
        let one = get(&fdt, &format!("{EFUSE}/lvts1-calib@1bc"), "phandle");
        let two = get(&fdt, &format!("{EFUSE}/lvts2-calib@1d0"), "phandle");
        assert_eq!(get(&fdt, LVTS, "nvmem-cells"), [one.clone(), two].concat());
        assert_eq!(get(&fdt, SVS, "nvmem-cells"), [vec![0x12], one].concat());

        let mut all = Vec::new();
        phandles(&fdt.root, &mut all);
        let total = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), total, "duplicate phandles");
        assert_eq!(Fdt::parse(&fdt.to_bytes()?)?, fdt);

        // A tree that already changed upstream is left alone.
        let mut again = fdt.clone();
        assert!(!patch_calibration(&mut again)?);
        assert_eq!(patch_thermal(&mut again)?.len(), ZONES.len());
        assert_eq!(again, fdt);
        Ok(())
    }

    struct System {
        _dir: TempDir,
        root: PathBuf,
    }

    impl System {
        fn new() -> Result<Self> {
            let dir = TempDir::new("tillyos-magneton-dtb-")?;
            let root = dir.path().to_path_buf();
            let mediatek = root.join(format!("usr/lib/linux-image-{VERSION}/mediatek"));
            fs::create_dir_all(&mediatek).at(&mediatek)?;
            for sku in ["393216", "393218"] {
                let path = mediatek.join(format!("mt8186-corsola-magneton-sku{sku}.dtb"));
                fs::write(&path, fixture().to_bytes()?).at(&path)?;
            }
            let other = mediatek.join("mt8183-kukui-other.dtb");
            fs::write(&other, b"not magneton").at(&other)?;
            Ok(Self { _dir: dir, root })
        }

        #[cfg(unix)]
        fn with_efuse(self, words: [u32; 10]) -> Result<Self> {
            let node = self
                .root
                .join("sys/firmware/devicetree/base/soc")
                .join(EFUSE_NODE);
            let device = self.root.join("sys/bus/nvmem/devices/nvmem0");
            fs::create_dir_all(&node).at(&node)?;
            fs::create_dir_all(&device).at(&device)?;
            std::os::unix::fs::symlink(&node, device.join("of_node")).at(&device)?;
            let mut data = vec![0u8; 0x1000];
            data[BLOCK_OFFSET..BLOCK_OFFSET + BLOCK_LEN].copy_from_slice(&block(words));
            fs::write(device.join("nvmem"), data).at(&device)?;
            Ok(self)
        }

        fn out(&self) -> PathBuf {
            self.root.join("boot/dtbs").join(VERSION)
        }

        fn patched(&self) -> Result<Fdt> {
            let path = self
                .out()
                .join("mediatek/mt8186-corsola-magneton-sku393218.dtb");
            Fdt::parse(&fs::read(&path).at(&path)?)
        }
    }

    #[cfg(unix)]
    #[test]
    fn build_calibrates_on_a_valid_efuse_and_is_idempotent() -> Result<()> {
        let system = System::new()?.with_efuse(BLOCK)?;
        let (outcome, notes) = build(&system.root, VERSION)?;
        assert_eq!(outcome, Outcome::Updated);
        assert!(notes.is_empty(), "{notes:?}");
        let fdt = system.patched()?;
        assert_thermal(&fdt);
        assert!(fdt.node(&format!("{EFUSE}/lvts1-calib@1bc")).is_some());
        assert_eq!(
            fs::read(system.out().join("mediatek/mt8183-kukui-other.dtb")).at(&system.root)?,
            b"not magneton"
        );
        let original = system.root.join(format!(
            "usr/lib/linux-image-{VERSION}/mediatek/mt8186-corsola-magneton-sku393218.dtb"
        ));
        assert_eq!(Fdt::parse(&fs::read(&original).at(&original)?)?, fixture());

        assert_eq!(build(&system.root, VERSION)?.0, Outcome::Unchanged);
        let entries: Vec<_> = fs::read_dir(system.root.join("boot/dtbs"))
            .at(&system.root)?
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(entries, [VERSION], "staging directories left behind");

        assert!(remove(&system.root, VERSION)?);
        assert!(!system.root.join("boot/dtbs").exists());
        Ok(())
    }

    #[test]
    fn build_without_valid_calibration_changes_only_the_thermal_zones() -> Result<()> {
        let system = System::new()?;
        let (outcome, notes) = build(&system.root, VERSION)?;
        assert_eq!(outcome, Outcome::Updated);
        assert!(
            notes
                .iter()
                .any(|n| n.contains("no valid LVTS calibration"))
        );
        let fdt = system.patched()?;
        assert_thermal(&fdt);
        assert!(fdt.node(&format!("{EFUSE}/lvts1-calib@1bc")).is_none());
        assert_eq!(get(&fdt, LVTS, "nvmem-cells"), [0x10, 0x11]);
        Ok(())
    }

    #[test]
    fn build_skips_other_kernels_and_directories_it_did_not_make() -> Result<()> {
        let system = System::new()?;
        assert!(build(&system.root, "../etc").is_err());
        assert_eq!(build(&system.root, "6.1.0-other")?.0, Outcome::NoMagneton);
        assert!(!system.root.join("boot/dtbs").exists());

        let foreign = system.out().join("mediatek");
        fs::create_dir_all(&foreign).at(&foreign)?;
        fs::write(foreign.join("mine.dtb"), b"someone else's").at(&foreign)?;
        let (outcome, notes) = build(&system.root, VERSION)?;
        assert_eq!(outcome, Outcome::Foreign);
        assert!(notes.iter().any(|n| n.contains("not made by TillyOS")));
        assert_eq!(
            fs::read(foreign.join("mine.dtb")).at(&foreign)?,
            b"someone else's"
        );
        assert!(!remove(&system.root, VERSION)?);
        assert!(foreign.join("mine.dtb").exists());
        for bad in ["", ".", "..", "-x", "--remove", "a/b"] {
            assert!(build(&system.root, bad).is_err(), "{bad:?}");
            assert!(remove(&system.root, bad).is_err(), "{bad:?}");
        }
        Ok(())
    }

    #[test]
    fn build_recovers_from_an_interrupted_run_and_repairs_changed_files() -> Result<()> {
        let system = System::new()?;
        assert_eq!(build(&system.root, VERSION)?.0, Outcome::Updated);
        let dtbs = system.root.join("boot/dtbs");
        let old = dtbs.join(format!(".{VERSION}.old"));
        let staging = dtbs.join(format!(".{VERSION}.new"));

        // Interrupted between the two renames: the previous result is restored.
        fs::rename(system.out(), &old).at(&old)?;
        fs::create_dir_all(&staging).at(&staging)?;
        assert_eq!(build(&system.root, VERSION)?.0, Outcome::Unchanged);
        assert!(system.out().join(STAMP).exists());
        assert!(!old.exists() && !staging.exists());

        let other = system.out().join("mediatek/mt8183-kukui-other.dtb");
        fs::write(&other, b"changed").at(&other)?;
        assert_eq!(build(&system.root, VERSION)?.0, Outcome::Updated);
        assert_eq!(fs::read(&other).at(&other)?, b"not magneton");
        assert!(!old.exists() && !staging.exists());
        Ok(())
    }

    #[test]
    fn build_all_covers_every_installed_kernel() -> Result<()> {
        let system = System::new()?;
        let other = system.root.join("usr/lib/linux-image-6.1.0-other/mediatek");
        fs::create_dir_all(&other).at(&other)?;
        let second = system.root.join("usr/lib/linux-image-7.4.0+deb13-arm64");
        fs::create_dir_all(&second).at(&second)?;
        fs::rename(
            system
                .root
                .join(format!("usr/lib/linux-image-{VERSION}/mediatek")),
            second.join("mediatek"),
        )
        .at(&second)?;
        let first = system
            .root
            .join(format!("usr/lib/linux-image-{VERSION}/mediatek"));
        fs::create_dir_all(&first).at(&first)?;
        for sku in ["393216", "393218"] {
            let path = first.join(format!("mt8186-corsola-magneton-sku{sku}.dtb"));
            fs::write(&path, fixture().to_bytes()?).at(&path)?;
        }

        let (changed, _) = build_all(&system.root)?;
        assert!(changed);
        let mut built: Vec<_> = fs::read_dir(system.root.join("boot/dtbs"))
            .at(&system.root)?
            .flatten()
            .map(|e| e.file_name().into_string().unwrap_or_default())
            .collect();
        built.sort();
        assert_eq!(built, [VERSION, "7.4.0+deb13-arm64"]);
        assert!(!build_all(&system.root)?.0, "a second run changes nothing");

        // A kernel whose trees cannot be built falls back to its own.
        let broken = second.join("mediatek/mt8186-corsola-magneton-sku393216.dtb");
        fs::write(&broken, b"not a device tree").at(&broken)?;
        let (changed, notes) = build_all(&system.root)?;
        assert!(changed);
        assert!(
            notes
                .iter()
                .any(|n| n.contains("using the kernel's device trees"))
        );
        assert!(!system.root.join("boot/dtbs/7.4.0+deb13-arm64").exists());
        assert!(system.out().join(STAMP).exists());
        Ok(())
    }
}
