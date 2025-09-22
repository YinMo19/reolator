use anyhow::Result;
use uni_ocr::{Language, OcrEngine, OcrOptions, OcrProvider};

#[tokio::main]
async fn main() -> Result<()> {
    // auto-detect best available provider
    let options = OcrOptions::default()
        .languages(vec![Language::Japanese, Language::English])
        .confidence_threshold(0.8)
        .timeout(std::time::Duration::from_secs(30));

    let engine = OcrEngine::new(OcrProvider::MacOS)?.with_options(options);

    // perform ocr on an image
    let text = engine.recognize_file("test.png").await?;
    println!("extracted text: {:?}", text.0);

    Ok(())
}
