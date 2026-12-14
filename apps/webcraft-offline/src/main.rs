//! WebCraft Offline, the sidecar (`docs/design.md` §28): the one program that runs on the offline machine. `webcraft-offline [<parcel>]`.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

use webcraft_offline_app::{Places, Sidecar, tr};

struct Window(Sidecar);

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| self.0.ui(ui));
    }
}

fn main() -> ExitCode {
    let parcel = std::env::args_os().nth(1).map(PathBuf::from);
    let sidecar = Sidecar::new(Places::of_this_machine(parcel));
    let viewport = egui::ViewportBuilder::default().with_title(tr("WebCraft Offline")).with_inner_size([880.0, 720.0]);
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Wgpu, ..Default::default() };
    match eframe::run_native(tr("WebCraft Offline"), options, Box::new(|_| Ok(Box::new(Window(sidecar))))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}: {e}", tr("WebCraft Offline couldn't open its window"));
            ExitCode::FAILURE
        }
    }
}
