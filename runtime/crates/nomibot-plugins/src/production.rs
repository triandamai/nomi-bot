//! Turns agent output into deliverable files. One adapter backs each creation capability.
//!
//! Agents write source material (Markdown, an image prompt, a script). Adapters turn it into
//! the finished file, so no agent ever handles a provider credential.

use async_trait::async_trait;
use base64::Engine as _;
use nomibot_core::{mask_secrets_in_text, slides_to_html, CapabilityId, CoreError};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

const MAX_MEDIA_BYTES: usize = 200 * 1024 * 1024;
const MEDIA_TIMEOUT: Duration = Duration::from_secs(300);
const DEFAULT_FRAME_SECS: f64 = 4.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionInput {
    pub title: String,
    pub media_type: String,
    pub content: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionRequest {
    pub capability: CapabilityId,
    pub title: String,
    /// What the agent wrote.
    pub source: String,
    /// Artifacts from the steps this one depends on.
    pub inputs: Vec<ProductionInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionOutput {
    pub media_type: String,
    pub content: Vec<u8>,
}

#[async_trait]
pub trait ProductionAdapter: Send + Sync {
    fn capability(&self) -> CapabilityId;
    /// Why this adapter cannot run right now, in words a person can act on.
    fn unavailable_reason(&self) -> Option<String>;
    async fn produce(&self, request: ProductionRequest) -> Result<ProductionOutput, CoreError>;
}

#[derive(Clone, Default)]
pub struct ProductionRegistry {
    adapters: Arc<RwLock<HashMap<CapabilityId, Arc<dyn ProductionAdapter>>>>,
}

impl ProductionRegistry {
    pub fn register(&self, adapter: Arc<dyn ProductionAdapter>) {
        if let Ok(mut adapters) = self.adapters.write() {
            adapters.insert(adapter.capability(), adapter);
        }
    }

    pub fn get(&self, capability: CapabilityId) -> Option<Arc<dyn ProductionAdapter>> {
        self.adapters.read().ok()?.get(&capability).cloned()
    }
}

/// Models often wrap a whole document in one code fence. Remove it.
fn unwrap_code_fence(source: &str) -> &str {
    let trimmed = source.trim();
    let Some(rest) = trimmed.strip_prefix("```") else {
        return trimmed;
    };
    let Some((language, body)) = rest.split_once('\n') else {
        return trimmed;
    };
    let whole_document = matches!(language.trim(), "" | "markdown" | "md");
    match body.strip_suffix("```") {
        Some(inner) if whole_document && !inner.contains("```") => inner.trim(),
        _ => trimmed,
    }
}

fn require_source(source: &str) -> Result<&str, CoreError> {
    let source = unwrap_code_fence(source);
    if source.is_empty() {
        return Err(CoreError::runtime(
            "The agent returned nothing to turn into a deliverable.",
            true,
        ));
    }
    Ok(source)
}

pub struct DocumentAdapter;

#[async_trait]
impl ProductionAdapter for DocumentAdapter {
    fn capability(&self) -> CapabilityId {
        CapabilityId::DocumentCreate
    }
    fn unavailable_reason(&self) -> Option<String> {
        None
    }
    async fn produce(&self, request: ProductionRequest) -> Result<ProductionOutput, CoreError> {
        Ok(ProductionOutput {
            media_type: "text/markdown".into(),
            content: require_source(&request.source)?.as_bytes().to_vec(),
        })
    }
}

/// Builds one self-contained HTML file that opens offline and prints to PDF.
pub struct PresentationAdapter;

#[async_trait]
impl ProductionAdapter for PresentationAdapter {
    fn capability(&self) -> CapabilityId {
        CapabilityId::PresentationCreate
    }
    fn unavailable_reason(&self) -> Option<String> {
        None
    }
    async fn produce(&self, request: ProductionRequest) -> Result<ProductionOutput, CoreError> {
        let source = require_source(&request.source)?;
        Ok(ProductionOutput {
            media_type: "text/html".into(),
            content: slides_to_html(&request.title, source).into_bytes(),
        })
    }
}

/// A connected OpenAI-compatible media account. `Debug` is omitted so the key cannot be logged.
#[derive(Clone)]
pub struct MediaApiConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub voice: String,
}

async fn post_media(
    http: &reqwest::Client,
    config: &MediaApiConfig,
    route: &str,
    body: Value,
) -> Result<Vec<u8>, CoreError> {
    let url = format!("{}/{route}", config.base_url.trim_end_matches('/'));
    let response = http
        .post(url)
        .bearer_auth(&config.api_key)
        .timeout(MEDIA_TIMEOUT)
        .json(&body)
        .send()
        .await
        .map_err(|_| CoreError::transport("Could not reach the media provider.", true))?;
    let status = response.status();
    if !status.is_success() {
        let retryable = status.as_u16() == 429 || status.is_server_error();
        let body = response.text().await.unwrap_or_default();
        let detail: String = mask_secrets_in_text(&body.replace(&config.api_key, "[REDACTED]"))
            .chars()
            .take(300)
            .collect();
        return Err(CoreError::transport(
            format!("The media provider returned HTTP {}. {detail}", status.as_u16()),
            retryable,
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|_| CoreError::transport("The media download was interrupted.", true))?;
    if bytes.is_empty() || bytes.len() > MAX_MEDIA_BYTES {
        return Err(CoreError::runtime(
            "The media provider returned an empty or oversized file.",
            false,
        ));
    }
    Ok(bytes.to_vec())
}

fn image_media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG") {
        Some("image/png")
    } else if bytes.starts_with(b"\xFF\xD8\xFF") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

pub struct ImageApiAdapter {
    http: reqwest::Client,
    config: MediaApiConfig,
}

impl ImageApiAdapter {
    pub fn new(http: reqwest::Client, config: MediaApiConfig) -> Self {
        Self { http, config }
    }
}

#[async_trait]
impl ProductionAdapter for ImageApiAdapter {
    fn capability(&self) -> CapabilityId {
        CapabilityId::ImageGenerate
    }
    fn unavailable_reason(&self) -> Option<String> {
        None
    }
    async fn produce(&self, request: ProductionRequest) -> Result<ProductionOutput, CoreError> {
        let prompt = require_source(&request.source)?;
        let body = json!({ "model": self.config.model, "prompt": prompt, "n": 1 });
        let bytes = post_media(&self.http, &self.config, "images/generations", body).await?;
        let content = serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|value| value["data"][0]["b64_json"].as_str().map(str::to_owned))
            .and_then(|encoded| {
                base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .ok()
            })
            .ok_or_else(|| {
                CoreError::runtime("The image provider did not return image data.", false)
            })?;
        let media_type = image_media_type(&content).ok_or_else(|| {
            CoreError::runtime("The image provider returned an unknown image format.", false)
        })?;
        Ok(ProductionOutput {
            media_type: media_type.into(),
            content,
        })
    }
}

pub struct AudioApiAdapter {
    http: reqwest::Client,
    config: MediaApiConfig,
}

impl AudioApiAdapter {
    pub fn new(http: reqwest::Client, config: MediaApiConfig) -> Self {
        Self { http, config }
    }
}

#[async_trait]
impl ProductionAdapter for AudioApiAdapter {
    fn capability(&self) -> CapabilityId {
        CapabilityId::AudioGenerate
    }
    fn unavailable_reason(&self) -> Option<String> {
        None
    }
    async fn produce(&self, request: ProductionRequest) -> Result<ProductionOutput, CoreError> {
        let body = json!({
            "model": self.config.model,
            "voice": self.config.voice,
            "input": require_source(&request.source)?,
            "response_format": "mp3",
        });
        Ok(ProductionOutput {
            media_type: "audio/mpeg".into(),
            content: post_media(&self.http, &self.config, "audio/speech", body).await?,
        })
    }
}

/// Assembles still frames and optional narration into an MP4 with a local ffmpeg.
pub struct FfmpegVideoAdapter {
    program: Option<PathBuf>,
}

impl FfmpegVideoAdapter {
    pub fn new(program: Option<PathBuf>) -> Self {
        Self { program }
    }

    async fn run(program: &Path, args: &[String]) -> Result<std::process::Output, CoreError> {
        let output = tokio::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output();
        tokio::time::timeout(MEDIA_TIMEOUT, output)
            .await
            .map_err(|_| CoreError::runtime("Video assembly took too long.", false))?
            .map_err(|_| CoreError::runtime("Could not start ffmpeg.", false))
    }
}

fn parse_duration(stderr: &str) -> Option<f64> {
    let value = stderr.split("Duration: ").nth(1)?.split(',').next()?;
    let mut seconds = 0.0;
    for part in value.trim().split(':') {
        seconds = seconds * 60.0 + part.parse::<f64>().ok()?;
    }
    (seconds > 0.0).then_some(seconds)
}

/// Deletes the working folder even when assembly fails.
struct WorkDir(PathBuf);

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[async_trait]
impl ProductionAdapter for FfmpegVideoAdapter {
    fn capability(&self) -> CapabilityId {
        CapabilityId::VideoGenerate
    }
    fn unavailable_reason(&self) -> Option<String> {
        self.program
            .is_none()
            .then(|| "Install ffmpeg to assemble videos.".into())
    }
    async fn produce(&self, request: ProductionRequest) -> Result<ProductionOutput, CoreError> {
        let program = self
            .program
            .as_deref()
            .ok_or_else(|| CoreError::runtime("Install ffmpeg to assemble videos.", false))?;
        let io = |_| CoreError::runtime("Could not prepare video files.", false);
        let work = WorkDir(std::env::temp_dir().join(format!("nomi-video-{}", uuid::Uuid::new_v4())));
        std::fs::create_dir_all(&work.0).map_err(io)?;

        let mut frames = Vec::new();
        let mut narration = None;
        for (index, input) in request.inputs.iter().enumerate() {
            let path = work.0.join(format!("input-{index}"));
            if input.media_type.starts_with("image/") {
                std::fs::write(&path, &input.content).map_err(io)?;
                frames.push(path);
            } else if input.media_type.starts_with("audio/") && narration.is_none() {
                std::fs::write(&path, &input.content).map_err(io)?;
                narration = Some(path);
            }
        }
        if frames.is_empty() {
            return Err(CoreError::runtime(
                "A video needs at least one image from an earlier step.",
                false,
            ));
        }

        let mut frame_secs = DEFAULT_FRAME_SECS;
        if let Some(path) = &narration {
            // Without an output file ffmpeg exits with an error, but still prints the duration.
            let args = ["-hide_banner", "-i"].map(String::from);
            let probe = [args.as_slice(), &[path.to_string_lossy().into_owned()]].concat();
            let probed = Self::run(program, &probe).await?;
            if let Some(total) = parse_duration(&String::from_utf8_lossy(&probed.stderr)) {
                frame_secs = total / frames.len() as f64;
            }
        }

        let output_path = work.0.join("video.mp4");
        let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y"]
            .map(String::from)
            .to_vec();
        for frame in &frames {
            args.extend(["-loop", "1", "-t"].map(String::from));
            args.push(format!("{frame_secs:.3}"));
            args.push("-i".into());
            args.push(frame.to_string_lossy().into_owned());
        }
        if let Some(path) = &narration {
            args.push("-i".into());
            args.push(path.to_string_lossy().into_owned());
        }
        let mut filter = String::new();
        for index in 0..frames.len() {
            filter.push_str(&format!(
                "[{index}:v]scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=30,format=yuv420p[v{index}];"
            ));
        }
        for index in 0..frames.len() {
            filter.push_str(&format!("[v{index}]"));
        }
        filter.push_str(&format!("concat=n={}:v=1:a=0[out]", frames.len()));
        args.extend(["-filter_complex".into(), filter, "-map".into(), "[out]".into()]);
        if narration.is_some() {
            args.push("-map".into());
            args.push(format!("{}:a", frames.len()));
            args.extend(["-c:a", "aac"].map(String::from));
        }
        args.extend(["-c:v", "libx264", "-movflags", "+faststart"].map(String::from));
        args.push(output_path.to_string_lossy().into_owned());

        let result = Self::run(program, &args).await?;
        if !result.status.success() {
            return Err(CoreError::runtime(
                "ffmpeg could not assemble the video from these files.",
                false,
            ));
        }
        let content = std::fs::read(&output_path)
            .map_err(|_| CoreError::runtime("ffmpeg did not produce a video.", false))?;
        Ok(ProductionOutput {
            media_type: "video/mp4".into(),
            content,
        })
    }
}
