// Hide the console window in release builds on Windows.
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

use eframe::egui;
use open_photosvz::app::PhotosApp;
use open_photosvz::config::{AppPaths, Backend, Settings};
use open_photosvz::platform::parse_args;

fn load_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/icons/app.png"))
        .ok()?
        .into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

/// Chooses the renderer: the compiled-in backend that matches the user's setting, with
/// `--glow` / `--wgpu` command-line overrides.
fn choose_backend(setting: Backend) -> (eframe::Renderer, &'static str) {
    let args: Vec<String> = std::env::args().collect();
    let want = if args.iter().any(|a| a == "--wgpu") {
        Backend::Wgpu
    } else if args.iter().any(|a| a == "--glow") {
        Backend::Glow
    } else {
        setting
    };
    #[cfg(all(feature = "glow", feature = "wgpu"))]
    {
        match want {
            Backend::Glow => (eframe::Renderer::Glow, "OpenGL (glow)"),
            Backend::Wgpu => (eframe::Renderer::Wgpu, "wgpu"),
        }
    }
    #[cfg(all(feature = "glow", not(feature = "wgpu")))]
    {
        let _ = want;
        (eframe::Renderer::Glow, "OpenGL (glow)")
    }
    #[cfg(all(feature = "wgpu", not(feature = "glow")))]
    {
        let _ = want;
        (eframe::Renderer::Wgpu, "wgpu")
    }
    #[cfg(not(any(feature = "glow", feature = "wgpu")))]
    {
        compile_error!("enable at least one rendering backend: `glow` (default) or `wgpu`");
    }
}

fn main() {
    let initial = parse_args(std::env::args_os());
    let paths = AppPaths::resolve();
    let settings = Settings::load_from(&paths.settings_file());
    let (renderer, backend_name) = choose_backend(settings.backend);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(open_photosvz::APP_NAME)
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([620.0, 420.0])
        .with_drag_and_drop(true);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer,
        ..Default::default()
    };

    let result = eframe::run_native(
        open_photosvz::APP_NAME,
        options,
        Box::new(move |cc| {
            Ok(Box::new(PhotosApp::new(
                cc,
                settings,
                paths,
                initial,
                backend_name,
            )))
        }),
    );
    if let Err(e) = result {
        // Graceful message instead of a silent crash when the graphics backend is unsupported.
        let text = format!(
            "Open PhotosVZ could not start its graphics backend ({backend_name}).\n\n{e}\n\n\
             Try updating your graphics driver, or start the program with the other renderer:\n\
               OpenPhotosVZ.exe --glow     (OpenGL 2.0+, widest compatibility)\n\
               OpenPhotosVZ.exe --wgpu     (only in builds compiled with the wgpu feature)"
        );
        eprintln!("{text}");
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Open PhotosVZ")
            .set_description(text)
            .show();
        std::process::exit(1);
    }
}
