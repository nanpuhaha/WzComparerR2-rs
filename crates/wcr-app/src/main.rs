//! 데스크톱 실행 진입점.

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("WzComparerR2 (Rust) — 스타터")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "wcr-app",
        options,
        Box::new(|cc| Ok(Box::new(wcr_app::WcrApp::new(cc)))),
    )
}
