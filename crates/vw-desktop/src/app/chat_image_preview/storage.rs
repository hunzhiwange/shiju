use base64::{Engine as _, engine::general_purpose::STANDARD};
use gateway_endpoint::GatewayEndpoint;
use iced::futures::TryStreamExt;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use sha2::{Digest, Sha256};
use std::{
    fmt,
    fs::{self, OpenOptions},
    io::{BufWriter, Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use vw_gateway_client::{
    GatewayClient,
    media::{MAX_MEDIA_ASSET_BYTES, MediaAsset, MediaAssetSource, MediaJobId, MediaSessionQuery},
};

const READ_ERROR: &str = "无法预览媒体图片";
const WRITE_ERROR: &str = "无法写入媒体文件";
const SIZE_ERROR: &str = "媒体输入或产物超出大小限制";
const MAX_IMAGE_EDGE: u32 = 8192;
const MAX_PIXEL_BYTES: u64 = 128 * 1024 * 1024;
static THUMBNAIL_LOADS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

#[derive(Clone, PartialEq)]
pub(crate) enum Source {
    NoteAttachment {
        kind: &'static str,
        file: gateway_desktop_settings::note_files::Attachment,
        window: Option<iced::window::Id>,
        target: Option<u64>,
    },
    TaskAttachment {
        project: String,
        task: String,
        file: vw_api_agent_scheduler::AgentSchedulerTaskAttachmentDto,
    },
    Draft(String),
    SubagentDraft { path: String, composer: iced::widget::Id },
    Queued { path: String, created_ms: u64 },
    Message { path: String, session_id: Option<String>, message_key: Option<String> },
    Gateway { session_id: String, job_id: MediaJobId, asset: MediaAsset },
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoteAttachment { .. } => f.write_str("NoteAttachmentImage"),
            Self::TaskAttachment { .. } => f.write_str("TaskAttachmentImage"),
            Self::Draft(_) => f.write_str("DraftImage"),
            Self::SubagentDraft { .. } => f.write_str("SubagentDraftImage"),
            Self::Queued { .. } => f.write_str("QueuedImage"),
            Self::Message { .. } => f.write_str("MessageImage"),
            Self::Gateway { .. } => f.write_str("GatewayImage"),
        }
    }
}

impl Source {
    pub(crate) fn attachment(
        path: String,
        session_id: Option<&str>,
        sequence: u64,
        index: usize,
    ) -> Self {
        Self::Message {
            path,
            session_id: session_id.map(str::to_owned),
            message_key: Some(format!("seq:{sequence}:attachment:{index}")),
        }
    }

    pub(crate) fn path(&self) -> Option<&str> {
        match self {
            Self::Draft(path) | Self::SubagentDraft { path, .. } | Self::Queued { path, .. } | Self::Message { path, .. } => {
                Some(path)
            }
            Self::Gateway { .. } | Self::TaskAttachment { .. } | Self::NoteAttachment { .. } => None,
        }
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Self::NoteAttachment { file, .. } => safe_name(&file.name),
            Self::TaskAttachment { file, .. } => safe_name(&file.name),
            Self::Gateway { asset, .. } => format!("shiju-{}", asset.id),
            Self::Message { path, .. } if path.starts_with("data:") => "image".to_owned(),
            _ => self
                .path()
                .and_then(|path| Path::new(path).file_name())
                .and_then(|name| name.to_str())
                .map(safe_name)
                .filter(|name| !matches!(name.as_str(), "" | "." | ".."))
                .unwrap_or_else(|| "image".to_owned()),
        }
    }

    pub(crate) fn can_save(&self) -> bool {
        !matches!(
            self,
            Self::Message { session_id: None, .. }
                | Self::TaskAttachment { .. }
                | Self::NoteAttachment { target: None, .. }
        )
    }
}

#[derive(Clone)]
pub(crate) struct Loaded {
    pub(crate) image: RgbaImage,
    pub(crate) handle: iced::widget::image::Handle,
    pub(crate) original: Download,
    pub(crate) thumbnail: Option<iced::widget::image::Handle>,
}

impl fmt::Debug for Loaded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedImage").field("dimensions", &self.image.dimensions()).finish()
    }
}

#[derive(Clone)]
pub(crate) struct Download {
    name: String,
    bytes: Arc<Vec<u8>>,
    format: ImageFormat,
}

impl fmt::Debug for Download {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DownloadImage").field("format", &self.format).finish()
    }
}

impl Download {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }
}

fn edit_directory() -> Option<PathBuf> {
    crate::app::project_dirs().map(|dirs| dirs.data_local_dir().join("chat-image-edits"))
}

fn add_part(hash: &mut Sha256, part: &str) {
    hash.update((part.len() as u64).to_le_bytes());
    hash.update(part.as_bytes());
}

pub(crate) fn edited_path(source: &Source, endpoint: &GatewayEndpoint) -> Option<PathBuf> {
    let mut hash = Sha256::new();
    let tenant = endpoint.tenant_scope();
    for part in [
        &endpoint.base_url(),
        tenant.platform_id().as_ref(),
        tenant.company_id().as_ref(),
        endpoint.user_id().as_ref(),
    ] {
        add_part(&mut hash, part);
    }
    match source {
        Source::Message { path, session_id: Some(session_id), message_key } => {
            add_part(&mut hash, "message");
            add_part(&mut hash, session_id);
            add_part(&mut hash, message_key.as_deref().unwrap_or_default());
            add_part(&mut hash, path);
        }
        Source::Gateway { session_id, job_id, asset } => {
            let MediaAssetSource::Image { image_id } = &asset.source else { return None };
            add_part(&mut hash, "gateway");
            add_part(&mut hash, session_id);
            add_part(&mut hash, &job_id.to_string());
            add_part(&mut hash, &asset.id);
            add_part(&mut hash, image_id);
        }
        _ => return None,
    }
    let directory = edit_directory()?.join("history");
    Some(directory.join(format!("{}.png", hex::encode(hash.finalize()))))
}

pub(crate) async fn load(
    source: Source,
    endpoint: GatewayEndpoint,
) -> Result<Loaded, &'static str> {
    let name = source.name();
    let thumbnail = matches!(&source, Source::Gateway { .. });
    let edited = edited_path(&source, &endpoint);
    if let Some(path) = edited.filter(|path| path.is_file()) {
        return decode_file(path, name, thumbnail).await;
    }
    match source {
        Source::NoteAttachment { kind, file, .. } => {
            let client = GatewayClient::new(endpoint).map_err(|_| READ_ERROR)?;
            let gateway = gateway_desktop_settings::GatewayDesktopSettingsClient::new(
                client.transport().clone(),
            );
            let bytes = gateway.download_note_file(kind, &file).await.map_err(|_| READ_ERROR)?;
            background(move || decode(bytes, name, false)).await
        }
        Source::TaskAttachment { project, task, file } => {
            use crate::app::message::task_board;
            let client = GatewayClient::new(endpoint).map_err(|_| READ_ERROR)?;
            let scope =
                task_board::resolve_task_board_scheduler_scope_with_client(&client, &project)
                    .await
                    .map_err(|_| READ_ERROR)?;
            let bytes =
                task_board::fetch_task_attachment(&client, &scope, &task, &file, READ_ERROR)
                    .await
                    .map_err(|_| READ_ERROR)?;
            background(move || decode(bytes, name, false)).await
        }
        Source::Message { path, .. } if path.starts_with("data:") => {
            background(move || decode(data_image(&path)?, name, false)).await
        }
        Source::Draft(path) | Source::SubagentDraft { path, .. } | Source::Queued { path, .. } | Source::Message { path, .. } => {
            let path = PathBuf::from(path);
            if !path.is_absolute() {
                return Err(READ_ERROR);
            }
            decode_file(path, name, false).await
        }
        Source::Gateway { session_id, job_id, asset } => {
            let bytes = gateway_image_bytes(endpoint, session_id, job_id, &asset).await?;
            background(move || decode(bytes, name, true)).await
        }
    }
}

pub(crate) async fn load_thumbnail(
    source: Source,
    endpoint: GatewayEndpoint,
) -> Result<iced::widget::image::Handle, &'static str> {
    let _permit = THUMBNAIL_LOADS.acquire().await.map_err(|_| READ_ERROR)?;
    if let Some(path) = edited_path(&source, &endpoint).filter(|path| path.is_file()) {
        return background(move || {
            let (bitmap, _) = decode_bitmap(&read_image_file(&path)?)?;
            Ok(make_thumbnail(&bitmap))
        })
        .await;
    }
    let Source::Gateway { session_id, job_id, asset } = source else {
        return Err(READ_ERROR);
    };
    let bytes = gateway_image_bytes(endpoint, session_id, job_id, &asset).await?;
    background(move || {
        let (bitmap, _) = decode_bitmap(&bytes)?;
        Ok(make_thumbnail(&bitmap))
    })
    .await
}

async fn gateway_image_bytes(
    endpoint: GatewayEndpoint,
    session_id: String,
    job_id: MediaJobId,
    asset: &MediaAsset,
) -> Result<Vec<u8>, &'static str> {
    if !matches!(&asset.source, MediaAssetSource::Image { .. }) {
        return Err(READ_ERROR);
    }
    let client = GatewayClient::new(endpoint).map_err(|_| READ_ERROR)?;
    let scope = MediaSessionQuery { session_id };
    let mut stream = client.media_asset(&scope, job_id, asset).await.map_err(|_| READ_ERROR)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.try_next().await.map_err(|_| READ_ERROR)? {
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn decode_file(path: PathBuf, name: String, thumbnail: bool) -> Result<Loaded, &'static str> {
    background(move || decode(read_image_file(&path)?, name, thumbnail)).await
}

fn read_image_file(path: &Path) -> Result<Vec<u8>, &'static str> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|_| READ_ERROR)?;
    let metadata = file.metadata().map_err(|_| READ_ERROR)?;
    if !metadata.is_file() {
        return Err(READ_ERROR);
    }
    if metadata.len() > MAX_MEDIA_ASSET_BYTES {
        return Err(SIZE_ERROR);
    }
    let mut bytes = Vec::new();
    file.take(MAX_MEDIA_ASSET_BYTES + 1).read_to_end(&mut bytes).map_err(|_| READ_ERROR)?;
    if bytes.len() as u64 > MAX_MEDIA_ASSET_BYTES {
        return Err(SIZE_ERROR);
    }
    Ok(bytes)
}

fn data_image(uri: &str) -> Result<Vec<u8>, &'static str> {
    let (mime, encoded) = uri.split_once(";base64,").ok_or(READ_ERROR)?;
    if !matches!(
        mime,
        "data:image/png"
            | "data:image/jpeg"
            | "data:image/gif"
            | "data:image/webp"
            | "data:image/bmp"
    ) {
        return Err(READ_ERROR);
    }
    if encoded.len() as u64 > MAX_MEDIA_ASSET_BYTES.div_ceil(3) * 4 {
        return Err(SIZE_ERROR);
    }
    STANDARD.decode(encoded).map_err(|_| READ_ERROR)
}

fn decode(bytes: Vec<u8>, name: String, thumbnail: bool) -> Result<Loaded, &'static str> {
    let (bitmap, format) = decode_bitmap(&bytes)?;
    let thumbnail = thumbnail.then(|| make_thumbnail(&bitmap));
    let name = filename_with_extension(&name, image_extension(format).ok_or(READ_ERROR)?);
    let image = bitmap.into_rgba8();
    let handle = iced::widget::image::Handle::from_rgba(
        image.width(),
        image.height(),
        image.as_raw().clone(),
    );
    Ok(Loaded {
        image,
        handle,
        original: Download { name, bytes: Arc::new(bytes), format },
        thumbnail,
    })
}

pub(crate) async fn decode_exported_image(
    encoded: String,
) -> Result<iced::widget::image::Handle, String> {
    background(move || {
        let bytes = STANDARD.decode(encoded).map_err(|_| READ_ERROR)?;
        let (bitmap, _) = decode_bitmap(&bytes)?;
        let rgba = bitmap.into_rgba8();
        Ok(iced::widget::image::Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw()))
    })
    .await
    .map_err(str::to_owned)
}

pub(in crate::app) fn copy_image(image: &RgbaImage) -> Result<(), &'static str> {
    let pixels = arboard::ImageData {
        width: image.width() as usize,
        height: image.height() as usize,
        bytes: image.as_raw().as_slice().into(),
    };
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_image(pixels))
        .map_err(|_| "复制失败：系统剪贴板不可用或访问被拒绝")
}

pub(in crate::app) fn image_format(bytes: &[u8]) -> Result<ImageFormat, &'static str> {
    let format = image::guess_format(bytes).map_err(|_| READ_ERROR)?;
    image_extension(format).ok_or(READ_ERROR)?;
    Ok(format)
}

pub(in crate::app) fn decode_bitmap(bytes: &[u8]) -> Result<(DynamicImage, ImageFormat), &'static str> {
    if bytes.len() as u64 > MAX_MEDIA_ASSET_BYTES {
        return Err(SIZE_ERROR);
    }
    let format = image_format(bytes)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_EDGE);
    limits.max_image_height = Some(MAX_IMAGE_EDGE);
    limits.max_alloc = Some(MAX_PIXEL_BYTES);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().map_err(|_| READ_ERROR)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) * 4 > MAX_PIXEL_BYTES {
        return Err(SIZE_ERROR);
    }
    limits.reserve(decoder.total_bytes()).map_err(|_| SIZE_ERROR)?;
    decoder.set_limits(limits).map_err(|_| SIZE_ERROR)?;
    let orientation = decoder.orientation().map_err(|_| READ_ERROR)?;
    let mut bitmap = DynamicImage::from_decoder(decoder).map_err(|_| READ_ERROR)?;
    bitmap.apply_orientation(orientation);
    Ok((bitmap, format))
}

fn make_thumbnail(bitmap: &DynamicImage) -> iced::widget::image::Handle {
    let rgba = bitmap.thumbnail(640, 384).into_rgba8();
    iced::widget::image::Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw())
}

fn safe_name(name: &str) -> String {
    let mut result = String::new();
    for ch in name.chars().filter(|ch| !ch.is_control()) {
        if result.len() + ch.len_utf8() > 200 {
            break;
        }
        result.push(ch);
    }
    result
}

pub(crate) fn supports_image(name: &str) -> bool {
    ImageFormat::from_path(name)
        .is_ok_and(|format| format.reading_enabled() && image_extension(format).is_some())
}

fn image_extension(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Png => Some("png"),
        ImageFormat::Jpeg => Some("jpg"),
        ImageFormat::Gif => Some("gif"),
        ImageFormat::WebP => Some("webp"),
        ImageFormat::Bmp => Some("bmp"),
        _ => None,
    }
}

fn filename_with_extension(name: &str, extension: &str) -> String {
    let path = Path::new(name);
    if path.extension().and_then(|value| value.to_str()).is_some_and(|value| {
        value.eq_ignore_ascii_case(extension)
            || (extension == "jpg" && value.eq_ignore_ascii_case("jpeg"))
    }) {
        return name.to_owned();
    }
    path.with_extension(extension).to_string_lossy().into_owned()
}

pub(crate) async fn save(
    source: Source,
    endpoint: GatewayEndpoint,
    image: RgbaImage,
    max_draft_bytes: usize,
) -> Result<PathBuf, &'static str> {
    write_background(move || {
        let draft = matches!(&source, Source::Draft(_) | Source::SubagentDraft { .. } | Source::Queued { .. });
        let path = if draft {
            draft_path(&source, &image).ok_or(WRITE_ERROR)?
        } else {
            edited_path(&source, &endpoint).ok_or(WRITE_ERROR)?
        };
        fs::create_dir_all(path.parent().ok_or(WRITE_ERROR)?).map_err(|_| WRITE_ERROR)?;
        let limit = if draft { max_draft_bytes as u64 } else { MAX_MEDIA_ASSET_BYTES };
        write_atomic(&path, Some(limit), |writer| write_png(writer, &image))?;
        Ok(path)
    })
    .await
}

pub(super) async fn upload_note_image(
    endpoint: GatewayEndpoint,
    kind: &'static str,
    name: String,
    image: RgbaImage,
) -> Result<gateway_desktop_settings::note_files::Attachment, &'static str> {
    use gateway_desktop_settings::note_files::MAX_BYTES;

    const ERROR: &str = "无法保存附件";
    let name = filename_with_extension(&name, "png");
    let bytes = write_background(move || {
        use image::ImageEncoder;

        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(
                image.as_raw(),
                image.width(),
                image.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|_| ERROR)?;
        if bytes.len() > MAX_BYTES {
            return Err(SIZE_ERROR);
        }
        Ok(bytes)
    })
    .await?;
    let client = GatewayClient::new(endpoint).map_err(|_| ERROR)?;
    let gateway = gateway_desktop_settings::GatewayDesktopSettingsClient::new(
        client.transport().clone(),
    );
    gateway.upload_note_file(kind, &name, bytes, |_| {}).await.map_err(|_| ERROR)
}

fn draft_path(source: &Source, image: &RgbaImage) -> Option<PathBuf> {
    let mut hash = Sha256::new();
    hash.update(image.width().to_le_bytes());
    hash.update(image.height().to_le_bytes());
    hash.update(image.as_raw());
    let digest = hex::encode(hash.finalize());
    let name = filename_with_extension(&source.name(), "png");
    Some(edit_directory()?.join("drafts").join(digest).join(name))
}

pub(crate) async fn download(
    original: Download,
    edited: Option<RgbaImage>,
) -> Result<Option<PathBuf>, &'static str> {
    let extension = if edited.is_some() {
        "png"
    } else {
        image_extension(original.format).ok_or(WRITE_ERROR)?
    };
    let filename = filename_with_extension(original.name(), extension);
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_file_name(filename)
        .add_filter("Image", &[extension])
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_path_buf();
    write_background(move || {
        write_atomic(&path, None, |writer| match edited {
            Some(image) => write_png(writer, &image),
            None => writer.write_all(&original.bytes).map_err(|_| WRITE_ERROR),
        })?;
        Ok(Some(path))
    })
    .await
}

pub(crate) async fn saved_download(
    source: &Source,
    endpoint: &GatewayEndpoint,
) -> Result<Option<Download>, &'static str> {
    let Some(path) = edited_path(source, endpoint).filter(|path| path.is_file()) else {
        return Ok(None);
    };
    let name = filename_with_extension(&source.name(), "png");
    write_background(move || {
        let bytes = read_image_file(&path).map_err(|_| WRITE_ERROR)?;
        Ok(Download { name, bytes: Arc::new(bytes), format: ImageFormat::Png })
    })
    .await
    .map(Some)
}

fn write_png(writer: &mut BufWriter<&mut fs::File>, image: &RgbaImage) -> Result<(), &'static str> {
    use image::ImageEncoder;
    image::codecs::png::PngEncoder::new(writer)
        .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgba8)
        .map_err(|_| WRITE_ERROR)
}

fn write_atomic(
    path: &Path,
    max_bytes: Option<u64>,
    write: impl FnOnce(&mut BufWriter<&mut fs::File>) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    let directory = path.parent().ok_or(WRITE_ERROR)?;
    let mut file = tempfile::NamedTempFile::new_in(directory).map_err(|_| WRITE_ERROR)?;
    {
        let mut writer = BufWriter::new(file.as_file_mut());
        write(&mut writer)?;
        writer.flush().map_err(|_| WRITE_ERROR)?;
    }
    if let Some(max_bytes) = max_bytes
        && file.as_file().metadata().map_err(|_| WRITE_ERROR)?.len() > max_bytes
    {
        return Err(SIZE_ERROR);
    }
    file.as_file().sync_all().map_err(|_| WRITE_ERROR)?;
    file.persist(path).map_err(|_| WRITE_ERROR)?;
    Ok(())
}

async fn background<T: Send + 'static>(
    run: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
) -> Result<T, &'static str> {
    tokio::task::spawn_blocking(run).await.map_err(|_| READ_ERROR)?
}

async fn write_background<T: Send + 'static>(
    run: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
) -> Result<T, &'static str> {
    tokio::task::spawn_blocking(run).await.map_err(|_| WRITE_ERROR)?
}

mod diagram;
pub(crate) use diagram::export_diagram;
