//! WebCraft in the browser (WC-18a2): the editor window of `webcraft-ui` in eframe's web runner (wgpu: WebGPU where
//! available, WebGL2 otherwise). Build with `trunk build --release` from `apps/webcraft-web`, or `packaging/web/package.sh`.
//!
//! Files go through the Craft host bridge (`craft-web-host`, the same contract as every Craft web build). With
//! `?host=parent` (an `<iframe>` on a same-origin page) or `data-host="page"` on the canvas, the host page opens
//! `.webcraft` files into the editor (`webcraft:open`) and stores what it saves (`webcraft:save`, answered by
//! `webcraft:saved`); `webcraft:dirty` tells it about unsaved changes. Without a host, File, Open is the browser's file
//! picker and Save downloads the file. Folders, export, review drafts, publishing and agents are not part of the web build.
//! The area sizes and simple mode are kept in the browser's `localStorage` (`prefs`); nothing is sent anywhere.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(any(target_arch = "wasm32", test))]
mod files;
#[cfg(any(target_arch = "wasm32", test))]
mod keyboard;
#[cfg(any(target_arch = "wasm32", test))]
mod leaving;
#[cfg(any(target_arch = "wasm32", test))]
mod prefs;
#[cfg(any(target_arch = "wasm32", test))]
mod repaint;
#[cfg(any(target_arch = "wasm32", test))]
mod touches;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("webcraft-web only runs in the browser: build it with `trunk build --release` in apps/webcraft-web");
}
