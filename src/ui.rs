use std::sync::Arc;

use eframe::egui;
use egui::WindowLevel;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([400.0, 200.0])
            .with_transparent(true)
            .with_decorations(false)
            .with_resizable(true)
            .with_title("Floating Transparent Window")
            .with_window_level(WindowLevel::AlwaysOnTop),
        ..Default::default()
    };

    eframe::run_native(
        "Floating Window",
        options,
        Box::new(|cc| Ok(Box::new(MyApp::new(cc)))),
    )
}

#[derive(Default)]
struct MyApp {}

impl MyApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        let font_data = egui::FontData::from_owned(
            std::fs::read("/System/Library/Fonts/STHeiti Light.ttc")
                .ok()
                .expect("heiti load failed."),
        );

        fonts
            .font_data
            .insert("Hei".to_owned(), Arc::new(font_data));

        fonts
            .families
            .get_mut(&egui::FontFamily::Proportional)
            .expect("def error")
            .insert(0, "Hei".to_owned());

        cc.egui_ctx.set_fonts(fonts);

        Self {}
    }
}

impl eframe::App for MyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint();

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let font_id = egui::FontId::new(30.0, egui::FontFamily::Proportional);

                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.vertical_centered(|ui| {
                        let text = egui::RichText::new("黑体")
                            .font(font_id.clone())
                            .color(egui::Color32::ORANGE);

                        ui.label(text);
                    });
                });
            });
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.01]
    }
}
