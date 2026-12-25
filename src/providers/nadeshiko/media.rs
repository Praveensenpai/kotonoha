use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::media::{normalize_audio_to_opus, normalize_image_to_jpeg};
use crate::providers::{redact_secret, ProviderError};

pub const MAX_AUDIO_BYTES: usize = 15 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;

pub async fn download_bounded_bytes(
    client: &reqwest::Client,
    url: &str,
    timeout: Duration,
    max_bytes: usize,
    secret_to_redact: Option<&str>,
) -> Result<Vec<u8>, ProviderError> {
    let resp = tokio::time::timeout(timeout, client.get(url).send())
        .await
        .map_err(|_| ProviderError::Timeout("Media download timed out".to_string()))?
        .map_err(|e| {
            ProviderError::Network(redact_secret(
                &e.without_url().to_string(),
                secret_to_redact,
            ))
        })?;

    let status = resp.status();
    if !status.is_success() {
        return Err(ProviderError::ServerError {
            status: status.as_u16(),
            message: format!("Media download failed with HTTP {}", status.as_u16()),
        });
    }
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return Err(ProviderError::MediaTooLarge {
                limit_bytes: max_bytes,
            });
        }
    }

    let mut buf = Vec::new();
    let mut resp = resp;
    while let Some(chunk) = tokio::time::timeout(timeout, resp.chunk())
        .await
        .map_err(|_| ProviderError::Timeout("Media stream timed out".to_string()))?
        .map_err(|e| {
            ProviderError::Network(redact_secret(
                &e.without_url().to_string(),
                secret_to_redact,
            ))
        })?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(ProviderError::MediaTooLarge {
                limit_bytes: max_bytes,
            });
        }
        buf.extend_from_slice(&chunk);
    }

    if buf.is_empty() {
        return Err(ProviderError::InvalidResponse(
            "Downloaded media file was empty".to_string(),
        ));
    }
    Ok(buf)
}

pub async fn fetch_and_normalize_audio(
    client: &reqwest::Client,
    url: &str,
    dest_opus: &Path,
    timeout: Duration,
) -> Result<PathBuf, ProviderError> {
    let bytes = download_bounded_bytes(client, url, timeout, MAX_AUDIO_BYTES, None).await?;
    let parent = dest_opus.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .map_err(|e| ProviderError::InvalidResponse(format!("Cannot create media dir: {e}")))?;

    let dest = dest_opus.to_path_buf();
    let dest_clone = dest.clone();
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let mut raw = tempfile::Builder::new()
            .prefix(".koto_dl_aud_")
            .tempfile_in(dest_clone.parent().unwrap_or_else(|| Path::new(".")))?;
        use std::io::Write;
        raw.write_all(&bytes)?;
        raw.as_file().sync_all()?;
        normalize_audio_to_opus(raw.path(), &dest_clone)
    })
    .await
    .map_err(|e| ProviderError::InvalidResponse(format!("Audio task failed: {e}")))?
    .map_err(|e| ProviderError::InvalidResponse(format!("Invalid downloaded audio: {e}")))?;

    Ok(dest)
}

pub async fn fetch_and_normalize_image(
    client: &reqwest::Client,
    url: &str,
    dest_jpg: &Path,
    timeout: Duration,
) -> Result<PathBuf, ProviderError> {
    let bytes = download_bounded_bytes(client, url, timeout, MAX_IMAGE_BYTES, None).await?;
    let parent = dest_jpg.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .map_err(|e| ProviderError::InvalidResponse(format!("Cannot create media dir: {e}")))?;

    let dest = dest_jpg.to_path_buf();
    let dest_clone = dest.clone();
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let mut raw = tempfile::Builder::new()
            .prefix(".koto_dl_img_")
            .tempfile_in(dest_clone.parent().unwrap_or_else(|| Path::new(".")))?;
        use std::io::Write;
        raw.write_all(&bytes)?;
        raw.as_file().sync_all()?;
        normalize_image_to_jpeg(raw.path(), &dest_clone)
    })
    .await
    .map_err(|e| ProviderError::InvalidResponse(format!("Image task failed: {e}")))?
    .map_err(|e| ProviderError::InvalidResponse(format!("Invalid downloaded image: {e}")))?;

    Ok(dest)
}
