#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

mod resolver;

#[cfg(all(windows, target_arch = "x86_64"))]
mod dxgi;
#[cfg(all(windows, target_arch = "x86_64"))]
mod native;
#[cfg(all(windows, target_arch = "x86_64"))]
mod trainer;
#[cfg(all(windows, target_arch = "x86_64"))]
mod extras;
#[cfg(all(windows, target_arch = "x86_64"))]
mod assist;
#[cfg(all(windows, target_arch = "x86_64"))]
mod equipment;
#[cfg(all(windows, target_arch = "x86_64"))]
mod acquisition;
#[cfg(all(windows, target_arch = "x86_64"))]
mod armor_parts;
#[cfg(all(windows, target_arch = "x86_64"))]
mod spawn;
#[cfg(all(windows, target_arch = "x86_64"))]
mod vehicle_catalog;
#[cfg(all(windows, target_arch = "x86_64"))]
mod config;
#[cfg(all(windows, target_arch = "x86_64"))]
mod stats;
#[cfg(all(windows, target_arch = "x86_64"))]
mod experiments;
#[cfg(all(windows, target_arch = "x86_64"))]
mod cash;
#[cfg(all(windows, target_arch = "x86_64"))]
mod teleport;
#[cfg(all(windows, target_arch = "x86_64"))]
mod input;
#[cfg(all(windows, target_arch = "x86_64"))]
mod menu;
