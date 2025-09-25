use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use anyhow::Result;
use eframe::{App, NativeOptions, egui};
use egui::{Color32, FontFamily, FontId, Pos2, RichText};
use tokio::runtime::Builder;
use uni_ocr::{Language, OcrEngine, OcrOptions, OcrProvider};
use xcap::Monitor;

mod translator;
use translator::{Translator, TranslatorConfig};

/// calculate levenshtein instance.
///
/// origin see https://crates.io/crates/levenshtein
/// Copyright (c) 2016 Titus Wormer <tituswormer@gmail.com>
fn levenshtein(a: &str, b: &str) -> usize {
    let mut result = 0;

    /* Shortcut optimizations / degenerate cases. */
    if a == b {
        return result;
    }

    let length_a = a.chars().count();
    let length_b = b.chars().count();

    if length_a == 0 {
        return length_b;
    }

    if length_b == 0 {
        return length_a;
    }

    /* Initialize the vector.
     *
     * This is why it’s fast, normally a matrix is used,
     * here we use a single vector. */
    let mut cache: Vec<usize> = (1..).take(length_a).collect();
    let mut distance_a;
    let mut distance_b;

    /* Loop. */
    for (index_b, code_b) in b.chars().enumerate() {
        result = index_b;
        distance_a = index_b;

        for (index_a, code_a) in a.chars().enumerate() {
            distance_b = if code_a == code_b {
                distance_a
            } else {
                distance_a + 1
            };

            distance_a = cache[index_a];

            result = if distance_a > result {
                if distance_b > result {
                    result + 1
                } else {
                    distance_b
                }
            } else if distance_b > distance_a {
                distance_a + 1
            } else {
                distance_b
            };

            cache[index_a] = result;
        }
    }

    result
}

struct MyApp {
    ocr_text: String,
    translated_text: String,
    previous_ocr_text: String,
    is_running: bool,
    is_selecting: bool,
    selection_start: Option<Pos2>,
    selection_end: Option<Pos2>,
    stop_tx: Option<mpsc::Sender<()>>,
    ocr_result_rx: Option<mpsc::Receiver<String>>,
    translation_result_rx: Option<mpsc::Receiver<String>>,
    translation_tx: Option<mpsc::Sender<String>>,
    // Store the selected region
    capture_rect: Option<egui::Rect>,
    subtitle_position: Pos2,
    translator_config: TranslatorConfig,
    stop_flag: Arc<Mutex<bool>>,
}

impl Default for MyApp {
    fn default() -> Self {
        Self {
            ocr_text: String::new(),
            translated_text: String::new(),
            previous_ocr_text: String::new(),
            is_running: false,
            is_selecting: false,
            selection_start: None,
            selection_end: None,
            stop_tx: None,
            ocr_result_rx: None,
            translation_result_rx: None,
            translation_tx: None,
            capture_rect: None,
            subtitle_position: Pos2::ZERO,
            translator_config: TranslatorConfig::default(),
            stop_flag: Arc::new(Mutex::new(false)),
        }
    }
}

impl App for MyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(16));
        if self.is_selecting {
            let _ = self.handle_selection(ctx);
        } else {
            self.show_main_panel(ctx);
        }

        // Receive OCR results from the capture thread
        if let Some(rx) = &self.ocr_result_rx {
            while let Ok(txt) = rx.try_recv() {
                if txt != self.ocr_text {
                    self.ocr_text = txt.clone();

                    let distance = levenshtein(&txt, &self.previous_ocr_text);
                    let should_translate =
                        distance >= self.translator_config.levenshtein_threshold && txt.len() > 6;

                    if should_translate && !txt.trim().is_empty() {
                        // 发送翻译请求
                        if let Some(tx) = &self.translation_tx {
                            let _ = tx.send(txt.clone());
                        }
                    }

                    // 总是更新 previous_ocr_text，不管是否翻译
                    self.previous_ocr_text = txt;

                    ctx.request_repaint(); // Force repaint when text changes
                }
            }
        }

        // Receive translation results
        if let Some(rx) = &self.translation_result_rx {
            while let Ok(translated) = rx.try_recv() {
                if translated != self.translated_text {
                    self.translated_text = translated;
                    ctx.request_repaint();
                }
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.is_selecting {
            [0.0, 0.0, 0.0, 0.0] // Transparent for selection overlay
        } else if self.is_running {
            [0.0, 0.0, 0.0, 0.0] // Transparent for subtitle mode
        } else {
            [0.1, 0.1, 0.1, 0.9] // Semi-opaque background for main panel
        }
    }
}

impl MyApp {
    /// Handles the logic for the fullscreen selection window (viewport).
    fn handle_selection(&mut self, ctx: &egui::Context) -> Result<(), Box<dyn std::error::Error>> {
        // Get the primary monitor's geometry to create a perfectly sized overlay
        // instead of using the problematic `with_fullscreen`.
        let primary_monitor = Monitor::all()
            .ok()
            .and_then(|monitors| {
                monitors
                    .into_iter()
                    .find(|m| m.is_primary().unwrap_or(false))
            })
            .expect("Could not find primary monitor");

        let screen_size = egui::vec2(
            primary_monitor.width()? as f32,
            primary_monitor.height()? as f32,
        );

        let viewport_builder = egui::ViewportBuilder::default()
            // Manually set position and size to cover the screen without exclusive fullscreen
            .with_position(egui::pos2(
                primary_monitor.x()? as f32,
                primary_monitor.y()? as f32,
            ))
            .with_inner_size(screen_size)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top();

        // This creates an immediate, temporary viewport for the selection task.
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("selection_viewport"),
            viewport_builder,
            |ctx, _frame| {
                let pointer = ctx.input(|i| i.pointer.clone());

                if pointer.primary_pressed() {
                    self.selection_start = pointer.interact_pos();
                    self.selection_end = self.selection_start;
                }
                if pointer.primary_down() {
                    self.selection_end = pointer.interact_pos();
                }
                if pointer.primary_released() {
                    if let (Some(start), Some(end)) = (self.selection_start, self.selection_end) {
                        let rect = egui::Rect::from_two_pos(start, end);
                        // Ensure the rect has a positive size
                        if rect.width() > 1.0 && rect.height() > 1.0 {
                            self.capture_rect = Some(rect);
                            self.start_capture();
                        }
                    }
                    // Exit selection mode
                    self.is_selecting = false;
                    self.selection_start = None;
                    self.selection_end = None;
                }

                // Draw the semi-transparent overlay and the selection rectangle
                if let (Some(s), Some(e)) = (self.selection_start, self.selection_end) {
                    let rect = egui::Rect::from_two_pos(s, e);
                    let painter = ctx.layer_painter(egui::LayerId::new(
                        egui::Order::Foreground,
                        egui::Id::new("selection_painter"),
                    ));
                    // Semi-transparent black overlay
                    painter.rect_filled(ctx.screen_rect(), 0.0, Color32::from_black_alpha(100));
                    // The clear area for the selection
                    painter.rect_filled(rect, 0.0, Color32::TRANSPARENT);
                    // Red border around the selection
                    painter.rect_stroke(
                        rect,
                        0.0,
                        egui::Stroke::new(2.0, Color32::RED),
                        egui::StrokeKind::Inside,
                    );
                }

                // Close the viewport if Esc is pressed
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.is_selecting = false;
                    self.selection_start = None;
                    self.selection_end = None;
                }
            },
        );

        Ok(())
    }

    /// Shows the main control panel with Start/Stop buttons and OCR text.
    fn show_main_panel(&mut self, ctx: &egui::Context) {
        if self.is_running {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::default()
                        .fill(Color32::from_rgb(51, 51, 52))
                        .stroke(egui::Stroke::new(2.0, Color32::PURPLE))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ctx, |ui| {
                    // Clear the background explicitly
                    let rect = ui.available_rect_before_wrap();
                    // ui.painter()
                    //     .rect_filled(rect, 8.0, Color32::from_black_alpha(220));

                    // Make the entire window draggable
                    let response =
                        ui.interact(rect, egui::Id::new("ocr_drag_area"), egui::Sense::drag());

                    if response.dragged() {
                        self.subtitle_position += response.drag_delta();
                    }
                    // println!("{}", &self.ocr_text);

                    // Display the original OCR text
                    // let font_id = FontId::new(24.0, FontFamily::Proportional);

                    // ui.label(
                    //     RichText::new(&self.ocr_text)
                    //         .font(font_id.clone())
                    //         .color(Color32::LIGHT_GRAY),
                    // );

                    // Display the translated text if available
                    if !self.translated_text.trim().is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new(&self.translated_text)
                                .font(FontId::new(30.0, FontFamily::Proportional))
                                .color(Color32::WHITE)
                                .strong(),
                        );
                    }

                    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.stop_capture();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
        } else {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Start").clicked() && !self.is_running {
                        // Enter selection mode
                        self.is_selecting = true;
                    }

                    if ui.button("Stop").clicked() && self.is_running {
                        self.stop_capture();
                    }
                });
                ui.separator();

                if self.is_running {
                    ui.label("OCR and translation running...");
                    ui.label(format!("Original: {}", self.ocr_text));
                    if !self.translated_text.is_empty() {
                        ui.label(format!("Translated: {}", self.translated_text));
                    }
                    ui.label(format!(
                        "Levenshtein Threshold: {}",
                        self.translator_config.levenshtein_threshold
                    ));
                } else {
                    ui.label("Click Start to begin OCR capture");
                }
            });
        }
    }

    /// Starts the OCR capture thread for the stored screen region.
    fn start_capture(&mut self) {
        let Some(rect) = self.capture_rect else {
            return;
        };

        let (tx, rx) = mpsc::channel::<String>();
        let (stop_tx, _stop_rx) = mpsc::channel::<()>();
        let (translation_tx, translation_rx) = mpsc::channel::<String>();
        let (translation_result_tx, translation_result_rx) = mpsc::channel::<String>();

        self.ocr_result_rx = Some(rx);
        self.translation_result_rx = Some(translation_result_rx);
        self.translation_tx = Some(translation_tx.clone());
        self.stop_tx = Some(stop_tx.clone());
        self.is_running = true;

        // Start translation thread
        let translator_config = self.translator_config.clone();
        let stop_flag_clone = self.stop_flag.clone();
        // OCR thread
        let stop_flag_clone2 = self.stop_flag.clone();
        thread::spawn(move || {
            let rt = Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(async move {
                if translator_config.api_key.is_empty() {
                    eprintln!("OpenAI API key not set. Translation disabled.");
                    return;
                }

                let mut translator = match Translator::new(translator_config.api_key) {
                    Ok(t) => t
                        .with_model(translator_config.model)
                        .with_system_prompt(translator_config.system_prompt),
                    Err(e) => {
                        eprintln!("Failed to create translator: {}", e);
                        return;
                    }
                };

                if let Err(e) = translator
                    .init_database(&translator_config.database_url)
                    .await
                {
                    eprintln!("Failed to initialize database: {}", e);
                    return;
                }

                loop {
                    {
                        let stop_flag = stop_flag_clone.lock().unwrap();
                        if *stop_flag {
                            break;
                        }
                    }

                    if let Ok(text) = translation_rx.try_recv() {
                        match translator.translate(&text).await {
                            Ok(translated) => {
                                let _ = translation_result_tx.send(translated);
                            }
                            Err(e) => {
                                eprintln!("Translation failed: {}", e);
                            }
                        }
                    }

                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            });
        });

        thread::spawn(move || {
            let rt = Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(async move {
                let monitors = Monitor::all().expect("Failed to get monitors.");
                let monitor = monitors
                    .into_iter()
                    .find(|m| m.is_primary().unwrap_or(false))
                    .expect("No primary monitor found");

                // Convert egui's logical points to physical pixels for screen capture
                let x = rect.min.x as u32;
                let y = rect.min.y as u32;
                let width = rect.width() as u32;
                let height = rect.height() as u32;

                // Ensure width and height are not zero to prevent capture errors
                if width == 0 || height == 0 {
                    eprintln!("Capture area has zero width or height.");
                    return;
                }

                let mut interval = tokio::time::interval(Duration::from_millis(500));

                let options = OcrOptions::default()
                    .languages(vec![
                        Language::Japanese,
                        Language::Chinese,
                        Language::English,
                    ])
                    .confidence_threshold(0.7)
                    .timeout(Duration::from_secs(10));

                let engine = OcrEngine::new(OcrProvider::MacOS)
                    .unwrap()
                    .with_options(options);

                loop {
                    interval.tick().await;
                    {
                        let stop_flag = stop_flag_clone2.lock().unwrap();
                        if *stop_flag {
                            break;
                        }
                    }

                    if let Ok(img) = monitor.capture_region(x, y + 60, width, height) {
                        let image = image::DynamicImage::ImageRgba8(img);
                        image.save("screenshot.png").unwrap();
                        if let Ok(text) = engine.recognize_image(&image).await {
                            let cleaned_text = text.0.trim().to_string();
                            if !cleaned_text.is_empty() {
                                // Only send if text has actually changed to reduce updates
                                let _ = tx.send(cleaned_text);
                            }
                        }
                    } else {
                        eprintln!("Failed to capture screen region.");
                    }
                }
            });
        });

        // Reset stop flag when starting
        {
            let mut stop_flag = self.stop_flag.lock().unwrap();
            *stop_flag = false;
        }
    }

    /// Stop the capture and translation threads
    fn stop_capture(&mut self) {
        {
            let mut stop_flag = self.stop_flag.lock().unwrap();
            *stop_flag = true;
        }

        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }

        self.is_running = false;
        self.ocr_result_rx = None;
        self.translation_result_rx = None;
        self.translation_tx = None;
    }

    /// Load translator configuration from environment or config file
    fn load_translator_config() -> TranslatorConfig {
        let mut config = TranslatorConfig::default();

        // Try to load API key from environment
        if let Ok(api_key) = std::env::var("OPENAI_API_KEY") {
            config.api_key = api_key;
        }

        // Try to load other settings from environment
        if let Ok(model) = std::env::var("OPENAI_MODEL") {
            config.model = model;
        }

        if let Ok(db_url) = std::env::var("DATABASE_URL") {
            config.database_url = db_url;
        }

        config
    }
}

fn main() -> Result<(), eframe::Error> {
    dotenv::dotenv().ok();

    let options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([400.0, 300.0])
            .with_transparent(true)
            .with_decorations(false)
            .with_resizable(true)
            .with_title("Galgame OCR")
            .with_always_on_top(),
        multisampling: 4, // Enable multisampling to reduce artifacts
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    // Attempt to load a common Chinese/Japanese font on macOS
    let font_path = "/System/Library/Fonts/STHeiti Light.ttc";
    let font_data = match std::fs::read(font_path) {
        Ok(data) => egui::FontData::from_owned(data),
        Err(_) => {
            println!("Could not load font: {}, using default.", font_path);
            // Fallback to a font that is likely to exist.
            // Using a hardcoded path might be brittle, but it's a common location.
            egui::FontData::from_static(include_bytes!(
                "/System/Library/Fonts/Supplemental/Arial Unicode.ttf"
            ))
        }
    };

    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert("my_font".to_owned(), Arc::new(font_data));
    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "my_font".to_owned());

    eframe::run_native(
        "Galgame OCR",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts);
            let mut app = MyApp::default();
            app.translator_config = MyApp::load_translator_config();
            Ok(Box::new(app))
        }),
    )
}
