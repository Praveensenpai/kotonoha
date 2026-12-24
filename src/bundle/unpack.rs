use anyhow::{Context, Result};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

use super::{get_bundles_cache_dir, BundleManifest, UnpackedBundle};

const ZSTD_MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
const ZIP_MAGIC: [u8; 2] = [0x50, 0x4b];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveFormat {
    TarZstd,
    Zip,
}

fn detect_archive_format(path: &Path) -> Result<ArchiveFormat> {
    let mut f =
        File::open(path).with_context(|| format!("Failed to open bundle: {}", path.display()))?;
    let mut header = [0u8; 4];
    let n = f.read(&mut header)?;
    if n >= 4 && header == ZSTD_MAGIC {
        Ok(ArchiveFormat::TarZstd)
    } else if n >= 2 && header[..2] == ZIP_MAGIC {
        Ok(ArchiveFormat::Zip)
    } else {
        anyhow::bail!("Unrecognized bundle archive format for {}", path.display());
    }
}

fn unpack_tar_zstd(koto_path: &Path, cache_dir: &Path) -> Result<()> {
    let file = File::open(koto_path)?;
    let decoder = zstd::Decoder::new(file)?;
    let mut tar_archive = tar::Archive::new(decoder);
    tar_archive.unpack(cache_dir)?;
    Ok(())
}

fn extract_zip_entry(zip_file: &mut zip::read::ZipFile<'_>, cache_dir: &Path) -> Result<()> {
    let Some(path) = zip_file.enclosed_name() else {
        return Ok(());
    };
    let outpath = cache_dir.join(path);
    if zip_file.is_dir() {
        std::fs::create_dir_all(&outpath)?;
        return Ok(());
    }
    if let Some(parent) = outpath.parent().filter(|p| !p.exists()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut outfile = File::create(&outpath)?;
    std::io::copy(zip_file, &mut outfile)?;
    Ok(())
}

fn unpack_zip(koto_path: &Path, cache_dir: &Path) -> Result<()> {
    let file = File::open(koto_path)?;
    let mut archive = ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut zip_file = archive.by_index(i)?;
        extract_zip_entry(&mut zip_file, cache_dir)?;
    }
    Ok(())
}

fn safe_manifest_path(cache_dir: &Path, relative: &str) -> Result<std::path::PathBuf> {
    let rel = Path::new(relative);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::RootDir
            )
        })
    {
        anyhow::bail!("Invalid relative path in bundle manifest: {relative}");
    }
    Ok(cache_dir.join(rel))
}

fn unpack_into_cache_atomic(koto_path: &Path, cache_dir: &Path) -> Result<()> {
    let parent = cache_dir
        .parent()
        .context("Bundle cache directory has no parent")?;
    std::fs::create_dir_all(parent)?;
    let staging = tempfile::Builder::new()
        .prefix(".kotonoha_unpack_")
        .tempdir_in(parent)?;
    match detect_archive_format(koto_path)? {
        ArchiveFormat::TarZstd => unpack_tar_zstd(koto_path, staging.path())?,
        ArchiveFormat::Zip => unpack_zip(koto_path, staging.path())?,
    }
    if cache_dir.exists() {
        let _ = std::fs::remove_dir_all(cache_dir);
    }
    std::fs::rename(staging.path(), cache_dir)?;
    Ok(())
}

/// Unpack a .koto archive into the user cache directory if needed.
pub fn unpack_bundle(koto_path: &Path) -> Result<UnpackedBundle> {
    if !koto_path.exists() {
        anyhow::bail!("Bundle file not found: {}", koto_path.display());
    }

    let stem = koto_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("bundle");
    let canonical = koto_path
        .canonicalize()
        .unwrap_or_else(|_| koto_path.to_path_buf());
    let path_hash = format!("{:x}", md5::compute(canonical.to_string_lossy().as_bytes()));

    let koto_mtime = std::fs::metadata(koto_path)
        .and_then(|m| m.modified())
        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);

    let cache_dir = get_bundles_cache_dir().join(format!("{}_{}", stem, &path_hash[..8]));
    let manifest_path = cache_dir.join("manifest.json");

    let needs_unpack = if manifest_path.exists() {
        let manifest_mtime = std::fs::metadata(&manifest_path)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        koto_mtime > manifest_mtime
    } else {
        true
    };

    if needs_unpack {
        unpack_into_cache_atomic(koto_path, &cache_dir)?;
    }

    let manifest_data = std::fs::read_to_string(&manifest_path).with_context(|| {
        format!(
            "Failed to read manifest.json in bundle cache: {}",
            manifest_path.display()
        )
    })?;
    let manifest: BundleManifest = serde_json::from_str(&manifest_data)
        .with_context(|| "Failed to parse bundle manifest.json")?;

    let subtitle_path = safe_manifest_path(&cache_dir, &manifest.subtitle_file)?;
    let audio_path = safe_manifest_path(&cache_dir, &manifest.audio_file)?;

    Ok(UnpackedBundle {
        subtitle_path,
        audio_path,
    })
}

fn read_tar_zstd_manifest(koto_path: &Path) -> Result<BundleManifest> {
    let file = File::open(koto_path)?;
    let decoder = zstd::Decoder::new(file)?;
    let mut tar_archive = tar::Archive::new(decoder);
    for entry in tar_archive.entries()? {
        let mut entry = entry?;
        if !entry.path()?.ends_with("manifest.json") {
            continue;
        }
        let mut contents = String::new();
        entry.read_to_string(&mut contents)?;
        return Ok(serde_json::from_str(&contents)?);
    }
    anyhow::bail!(
        "manifest.json not found in bundle archive: {}",
        koto_path.display()
    )
}

fn read_zip_manifest(koto_path: &Path) -> Result<BundleManifest> {
    let file = File::open(koto_path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut manifest_file = archive
        .by_name("manifest.json")
        .with_context(|| "manifest.json not found in bundle archive")?;
    let mut contents = String::new();
    manifest_file.read_to_string(&mut contents)?;
    Ok(serde_json::from_str(&contents)?)
}

/// Read manifest.json directly from a .koto archive without unpacking everything.
pub fn read_bundle_manifest(koto_path: &Path) -> Result<BundleManifest> {
    match detect_archive_format(koto_path)? {
        ArchiveFormat::TarZstd => read_tar_zstd_manifest(koto_path),
        ArchiveFormat::Zip => read_zip_manifest(koto_path),
    }
}
