#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-dri — direct rendering inventory CLI.
//!
//! Usage:
//!   sigmaos-dri devices     # /dev/dri cards + drivers
//!   sigmaos-dri connectors  # DRM connectors + modes
//!   sigmaos-dri drivers     # mesa DRI drivers
//!   sigmaos-dri vulkan      # vulkan ICDs
//!   sigmaos-dri summary     # driver counts

use direct_rendering_infrastructure as lib;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str).unwrap_or("summary") {
        "devices" => {
            for d in lib::drm_devices() {
                println!(
                    "{:<24} {:<14} pci={}{}",
                    d.path,
                    d.driver,
                    d.pci_address.unwrap_or_default(),
                    if d.boot_vga { " [boot-vga]" } else { "" }
                );
                if let Some(r) = &d.render_path {
                    println!("{:<24} render: {}", "", r);
                }
            }
            ExitCode::SUCCESS
        }
        "connectors" => {
            for c in lib::connectors() {
                let modes = if c.modes.is_empty() {
                    String::new()
                } else {
                    format!(
                        "{} mode(s), max {}x{}",
                        c.modes.len(),
                        c.modes.iter().map(|m| m.0).max().unwrap_or(0),
                        c.modes.iter().map(|m| m.1).max().unwrap_or(0)
                    )
                };
                println!(
                    "{:<12} {:<12} {} {}",
                    c.name,
                    c.status,
                    modes,
                    if c.edid_present { "[edid]" } else { "" }
                );
            }
            ExitCode::SUCCESS
        }
        "drivers" => {
            for d in lib::mesa_drivers() {
                println!("{d}");
            }
            ExitCode::SUCCESS
        }
        "vulkan" => {
            for v in lib::vulkan_icds() {
                println!("{v}");
            }
            ExitCode::SUCCESS
        }
        "summary" => {
            let devs = lib::drm_devices();
            let m = lib::driver_summary(&devs);
            println!("{} DRM device(s)", devs.len());
            for (drv, n) in m {
                println!("  {drv}: {n}");
            }
            let cs = lib::connectors();
            let connected = cs.iter().filter(|c| c.status == "connected").count();
            println!("{} connector(s), {connected} connected", cs.len());
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: sigmaos-dri <devices|connectors|drivers|vulkan|summary>");
            ExitCode::from(2)
        }
    }
}
