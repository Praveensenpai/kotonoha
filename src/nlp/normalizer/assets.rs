use anyhow::{bail, Context, Result};
use flate2::read::GzDecoder;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use tar::Archive;

pub const NORMALIZER_VERSION: &str = "v1";

const MODEL_TARBALL_URL: &str =
    "https://github.com/Praveensenpai/kotonoha/releases/download/normalizer-v1/kotonoha-normalizer-v1.tar.gz";
const ORT_TARBALL_URL: &str =
    "https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-linux-x64-1.31.1.tgz";

pub const ENCODER_FILE: &str = "encoder_model_quantized.onnx";
pub const DECODER_FILE: &str = "decoder_model_quantized.onnx";
pub const DECODER_PAST_FILE: &str = "decoder_with_past_model_quantized.onnx";
pub const TOKENIZER_FILE: &str = "tokenizer.json";
const ORT_DYLIB_FILE: &str = "libonnxruntime.so";

static ASSET_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub struct NormalizerPaths {
    pub encoder: PathBuf,
    pub decoder: PathBuf,
    pub decoder_past: PathBuf,
    pub tokenizer: PathBuf,
    pub dylib: PathBuf,
}

pub fn normalizer_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    dirs::data_dir()
        .map(|p| p.join("kotonoha").join("normalizer"))
        .unwrap_or_else(|| home.join(".local/share/kotonoha/normalizer"))
}

fn has_model_files(dir: &Path) -> bool {
    [
        ENCODER_FILE,
        DECODER_FILE,
        DECODER_PAST_FILE,
        TOKENIZER_FILE,
    ]
    .iter()
    .all(|name| dir.join(name).exists())
}

fn resolve_existing_dylib(dir: &Path) -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("ORT_DYLIB_PATH") {
        let p = PathBuf::from(env_path);
        if p.exists() {
            return Some(p);
        }
    }
    let local = dir.join(ORT_DYLIB_FILE);
    local.exists().then_some(local)
}

pub fn ensure_normalizer_assets() -> Result<NormalizerPaths> {
    let dir = normalizer_dir();
    std::fs::create_dir_all(&dir)?;

    let need_model = !has_model_files(&dir);
    let need_dylib = resolve_existing_dylib(&dir).is_none();

    if need_model || need_dylib {
        let _guard = ASSET_LOCK
            .lock()
            .map_err(|_| anyhow::anyhow!("Normalizer asset lock poisoned"))?;
        let target_dir = dir.clone();
        std::thread::spawn(move || -> Result<()> {
            if !has_model_files(&target_dir) {
                download_and_extract_model(&target_dir)?;
            }
            if resolve_existing_dylib(&target_dir).is_none() {
                download_and_extract_dylib(&target_dir)?;
            }
            Ok(())
        })
        .join()
        .map_err(|_| anyhow::anyhow!("Normalizer download worker panicked"))??;
    }

    let dylib = resolve_existing_dylib(&dir)
        .ok_or_else(|| anyhow::anyhow!("libonnxruntime.so missing after download"))?;

    Ok(NormalizerPaths {
        encoder: dir.join(ENCODER_FILE),
        decoder: dir.join(DECODER_FILE),
        decoder_past: dir.join(DECODER_PAST_FILE),
        tokenizer: dir.join(TOKENIZER_FILE),
        dylib,
    })
}

fn download_bytes(url: &str, label: &str) -> Result<Vec<u8>> {
    eprintln!(" Downloading {label}...");
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()?;
    let resp = client
        .get(url)
        .send()
        .with_context(|| format!("Failed to connect to {url}"))?;
    if !resp.status().is_success() {
        bail!("Download failed ({}) for {url}", resp.status());
    }
    Ok(resp.bytes()?.to_vec())
}

fn download_and_extract_model(dir: &Path) -> Result<()> {
    let bytes = download_bytes(MODEL_TARBALL_URL, "anime normalizer model (~225 MB)")?;
    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = Archive::new(decoder);
    archive
        .unpack(dir)
        .context("Failed to unpack normalizer model archive")?;
    if !has_model_files(dir) {
        bail!("Extracted normalizer archive is missing required ONNX/tokenizer files");
    }
    eprintln!(" Installed anime normalizer model ({NORMALIZER_VERSION}).");
    Ok(())
}

fn download_and_extract_dylib(dir: &Path) -> Result<()> {
    let bytes = download_bytes(ORT_TARBALL_URL, "ONNX Runtime 1.31.1 (~20 MB)")?;
    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = Archive::new(decoder);
    let tmp_path = dir.join(format!("{ORT_DYLIB_FILE}.tmp.{}", std::process::id()));
    let dst_path = dir.join(ORT_DYLIB_FILE);

    for entry in archive.entries()? {
        let mut file = entry?;
        let path = file.path()?.to_path_buf();
        let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if file_name.starts_with("libonnxruntime.so.") && file.header().entry_type().is_file() {
            let mut out = std::fs::File::create(&tmp_path)?;
            std::io::copy(&mut file, &mut out)?;
            std::fs::rename(&tmp_path, &dst_path)?;
            eprintln!(" Installed ONNX Runtime runtime library.");
            return Ok(());
        }
    }
    if tmp_path.exists() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    bail!("No libonnxruntime.so found inside downloaded ONNX Runtime archive")
}
