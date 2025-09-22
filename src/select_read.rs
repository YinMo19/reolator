use eframe::{App, NativeOptions, egui};
use screenshots::Screen;
use std::sync::mpsc;
use std::thread;
use tokio::{
    runtime::Builder,
    time::{self, Duration},
};

struct MyApp {
    is_running: bool,
    stop_tx: Option<mpsc::Sender<()>>,
}

impl Default for MyApp {
    fn default() -> Self {
        Self {
            is_running: false,
            stop_tx: None,
        }
    }
}

impl MyApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self::default()
    }
}

impl App for MyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("screen reader");
            ui.label("press to start or stop");

            if ui.button("start").clicked() && !self.is_running {
                self.is_running = true;

                // Create channels
                let (image_tx, image_rx) = mpsc::channel::<screenshots::image::RgbaImage>();
                let (stop_tx, stop_rx) = mpsc::channel::<()>();

                self.stop_tx = Some(stop_tx);

                // Spawn the producer task
                thread::spawn(move || {
                    let rt = Builder::new_current_thread().enable_all().build().unwrap();
                    rt.block_on(async move {
                        let screen = Screen::all().unwrap().get(0).unwrap().to_owned();
                        let mut interval = time::interval(Duration::from_millis(500));

                        loop {
                            interval.tick().await;

                            // Check for stop signal
                            if stop_rx.try_recv().is_ok() {
                                break;
                            }

                            if let Ok(image) = screen.capture() {
                                if let Err(_) = image_tx.send(image) {
                                    // Receiver dropped, exit
                                    break;
                                }
                            }
                        }
                    });
                });

                // Spawn the consumer task
                thread::spawn(move || {
                    // This thread will block, so no need for async runtime here
                    while let Ok(image) = image_rx.recv() {
                        println!("recv new image {} x {}", image.width(), image.height());
                    }
                });
            }

            if ui.button("stop").clicked() && self.is_running {
                self.is_running = false;
                if let Some(tx) = self.stop_tx.take() {
                    let _ = tx.send(());
                }
            }

            if self.is_running {
                ui.label("background reading...");
            } else {
                ui.label("waiting to start...");
            }
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), eframe::Error> {
    let rt = Builder::new_multi_thread().enable_all().build().unwrap();

    rt.block_on(async {
        let options = NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([400.0, 200.0])
                .with_transparent(true)
                .with_decorations(false)
                .with_resizable(true)
                .with_title("Floating Transparent Window"),
            ..Default::default()
        };

        eframe::run_native(
            "screen read demo",
            options,
            Box::new(|cc| Ok(Box::new(MyApp::new(cc)))),
        )
    })
}
