#![forbid(unsafe_code)]
//! SigmaOS-direct-rendering-infrastructure — DRM/KMS/GBM inventory.
//!
//! Enumerates /dev/dri devices, /sys/class/drm connectors + modes,
//! GPU drivers (i915/amdgpu/nouveau), and mesa/vulkan ICD dirs.

use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct DrmDevice {
    pub path: String,                // /dev/dri/card0
    pub render_path: Option<String>, // /dev/dri/renderD128
    pub driver: String,              // i915, amdgpu, nouveau, virtio_gpu
    pub pci_address: Option<String>,
    pub boot_vga: bool,
}

/// Resolve driver for a DRM device via sysfs device/driver symlink.
pub fn device_driver(dev_name: &str) -> Option<String> {
    // /sys/class/drm/<dev>/device/driver is a symlink to .../bus/pci/drivers/<name>
    let link = format!("/sys/class/drm/{dev_name}/device/driver");
    std::fs::read_link(&link)
        .ok()
        .map(|p| {
            p.file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .filter(|s| !s.is_empty())
}

/// PCI address of a DRM device.
pub fn device_pci(dev_name: &str) -> Option<String> {
    let link = format!("/sys/class/drm/{dev_name}/device");
    std::fs::canonicalize(&link)
        .ok()
        .and_then(|p| p.file_name().map(|s| s.to_string_lossy().into_owned()))
}

/// Enumerate DRM card devices.
pub fn drm_devices() -> Vec<DrmDevice> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/dev/dri") else {
        return out;
    };
    let mut cards: Vec<String> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("card") && n[4..].chars().all(|c| c.is_ascii_digit()) {
                Some(n)
            } else {
                None
            }
        })
        .collect();
    cards.sort_by_key(|c| c[4..].parse::<u32>().unwrap_or(0));
    for card in cards {
        let driver = device_driver(&card).unwrap_or_else(|| "unknown".into());
        let pci = device_pci(&card);
        let boot_vga = std::fs::read_to_string(format!("/sys/class/drm/{card}/device/boot_vga"))
            .map(|s| s.trim() == "1")
            .unwrap_or(false);
        // find render node
        let render = format!("renderD{}", &card[4..]);
        let render_path = if Path::new(&format!("/dev/dri/{render}")).exists() {
            Some(format!("/dev/dri/{render}"))
        } else {
            None
        };
        out.push(DrmDevice {
            path: format!("/dev/dri/{card}"),
            render_path,
            driver,
            pci_address: pci,
            boot_vga,
        });
    }
    out
}

/// Connector info from sysfs.
#[derive(Debug, Clone)]
pub struct Connector {
    pub name: String,           // eDP-1, HDMI-A-1
    pub status: String,         // connected/disconnected/unknown
    pub modes: Vec<(u32, u32)>, // (width, height)
    pub edid_present: bool,
}

/// Enumerate connectors under /sys/class/drm.
pub fn connectors() -> Vec<Connector> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/sys/class/drm") else {
        return out;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // connectors end with -N where N is digit, e.g. eDP-1, HDMI-A-1;
        // kernels ≥5.x prefix them with the card: card1-DP-2
        let stripped = name
            .strip_prefix("card")
            .and_then(|r| r.split_once('-').map(|(_, c)| c))
            .unwrap_or(&name);
        let is_conn = !name.starts_with("render")
            && stripped.contains('-')
            && stripped
                .rsplit('-')
                .next()
                .map(|s| s.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or(false);
        if !is_conn {
            continue;
        }
        let base = e.path();
        let status = std::fs::read_to_string(base.join("status"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "unknown".into());
        let mut modes = Vec::new();
        if let Ok(mrd) = std::fs::read_dir(base.join("modes")) {
            for m in mrd.flatten() {
                let mn = m.file_name().to_string_lossy().into_owned();
                // "1920x1080"
                if let Some((w, h)) = mn.split_once('x') {
                    if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                        modes.push((w, h));
                    }
                }
            }
        }
        modes.sort();
        modes.dedup();
        let edid = base.join("edid").exists();
        out.push(Connector {
            name: stripped.to_string(),
            status,
            modes,
            edid_present: edid,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// GPU driver inventory.
#[derive(Debug, Clone)]
pub struct GpuInfo {
    pub driver: String,
    pub devices: Vec<DrmDevice>,
    pub connectors: Vec<Connector>,
}

/// Mesa DRI driver dirs.
pub fn mesa_drivers() -> Vec<String> {
    let mut out = Vec::new();
    for dir in [
        "/usr/lib/x86_64-linux-gnu/dri",
        "/usr/lib64/dri",
        "/usr/lib/dri",
    ] {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.ends_with("_dri.so") {
                    out.push(n.trim_end_matches("_dri.so").to_string());
                }
            }
            if !out.is_empty() {
                break;
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Vulkan ICD files.
pub fn vulkan_icds() -> Vec<String> {
    let mut out = Vec::new();
    for dir in [
        "/usr/share/vulkan/icd.d",
        "/etc/vulkan/icd.d",
        "/usr/local/share/vulkan/icd.d",
    ] {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.ends_with(".json") {
                    out.push(n);
                }
            }
        }
    }
    out.sort();
    out
}

/// Summary: count devices by driver.
pub fn driver_summary(devices: &[DrmDevice]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for d in devices {
        *m.entry(d.driver.clone()).or_default() += 1;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_drm_scan() {
        let devs = drm_devices();
        // may be empty in VM without GPU — just ensure no panic
        for d in &devs {
            assert!(d.path.starts_with("/dev/dri/card"));
        }
    }

    #[test]
    fn connectors_parse() {
        let cs = connectors();
        for c in &cs {
            assert!(!c.name.is_empty());
        }
    }

    #[test]
    fn mesa_dirs() {
        let m = mesa_drivers();
        // don't assert non-empty — may not have mesa
        let _ = m.len();
    }
}
