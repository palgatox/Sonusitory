// No console in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod action;
mod app;
mod background;
mod components;
mod covers;
mod i18n;
mod motion;
mod session;
mod settings;
mod theme;
mod views;
mod wallpaper;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Sonusitory")
            .with_app_id("sonusitory")
            .with_inner_size([1320.0, 860.0])
            .with_min_inner_size([960.0, 620.0])
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/brand/icon.png")).expect("valid icon")),
        wgpu_options: wgpu_options(),
        ..Default::default()
    };
    eframe::run_native("Sonusitory", options, Box::new(|cc| Ok(Box::new(app::SonusitoryApp::new(cc)?))))
}

/// A single graphics backend: with the three defaults (Vulkan, DX12, GL) all their drivers
/// get loaded even though one is used (~50 MB extra). Vulkan if present; otherwise the usual.
/// `WGPU_BACKEND` still takes priority.
fn wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::{egui_wgpu, wgpu};
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    if wgpu::Backends::from_env().is_none() {
        let probe = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        if !pollster::block_on(probe.enumerate_adapters(wgpu::Backends::VULKAN)).is_empty() {
            setup.instance_descriptor.backends = wgpu::Backends::VULKAN;
        }
    }
    egui_wgpu::WgpuConfiguration { wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(setup), ..Default::default() }
}
