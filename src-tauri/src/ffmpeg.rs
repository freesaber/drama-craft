use crate::storage::{self, AppError, Result};
use chrono::Local;
use serde_json::Value;
use std::{
    env, fs,
    path::{Component, Path, PathBuf},
    process::Command,
    time::Duration,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MIN_SPAN: f64 = 0.1;

pub fn validate_trim(start: f64, end: f64, duration: f64) -> Result<(f64, f64)> {
    if !start.is_finite() || !end.is_finite() || !duration.is_finite() {
        return Err(AppError::new("input", "裁切时间无效"));
    }
    if duration < MIN_SPAN {
        return Err(AppError::new("input", "视频太短，无法裁切"));
    }
    let start = start.clamp(0.0, duration);
    let end = end.clamp(0.0, duration);
    if end - start < MIN_SPAN {
        return Err(AppError::new(
            "input",
            "保留片段至少需要 0.1 秒，请调整入点或出点",
        ));
    }
    Ok((start, end))
}

pub fn probe_duration(path: &Path) -> Result<f64> {
    let output = run(
        &ffprobe_binary()?,
        &[
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "json",
            path_arg(path)?,
        ],
    )?;
    parse_duration(&output)
}

pub fn trim_video(
    root: &Path,
    document: &str,
    reference: &str,
    start: f64,
    end: f64,
) -> Result<storage::Media> {
    let path = resolve_project_video(root, document, reference)?;
    let duration = probe_duration(&path)?;
    let (start, end) = validate_trim(start, end, duration)?;
    let parent = path
        .parent()
        .ok_or_else(|| AppError::new("path", "视频缺少父目录"))?;
    let temp = parent.join(format!(
        ".~dc-trim-{}-{}.mp4",
        path.file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("video"),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or(Duration::from_secs(0))
            .as_millis()
    ));
    let start_arg = format_seconds(start);
    let end_arg = format_seconds(end);
    let result = run(
        &ffmpeg_binary()?,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-i",
            path_arg(&path)?,
            "-ss",
            &start_arg,
            "-to",
            &end_arg,
            "-map",
            "0:v:0",
            "-map",
            "0:a:0?",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
            path_arg(&temp)?,
        ],
    );
    if let Err(error) = result {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if !temp.is_file() {
        return Err(AppError::new("ffmpeg", "裁切未写出文件"));
    }
    storage::replace_file_from(&path, &temp)?;
    let _ = fs::remove_file(&temp);
    storage::resolve_media(root, document, reference)
}

pub fn export_frame(
    root: &Path,
    document: &str,
    reference: &str,
    time: f64,
    destination: &str,
) -> Result<()> {
    export_frame_at(root, document, reference, time, destination, false)
}

pub fn export_tail_frame(
    root: &Path,
    document: &str,
    reference: &str,
    end: f64,
    destination: &str,
) -> Result<()> {
    export_frame_at(root, document, reference, end, destination, true)
}

fn export_frame_at(
    root: &Path,
    document: &str,
    reference: &str,
    time: f64,
    destination: &str,
    last_before: bool,
) -> Result<()> {
    let source = resolve_project_video(root, document, reference)?;
    let duration = probe_duration(&source)?;
    if !time.is_finite() || time < 0.0 || (last_before && time == 0.0) || time > duration + 0.05 {
        return Err(AppError::new("input", "导出帧的时间无效"));
    }
    let destination = validate_frame_destination(root, Path::new(destination))?;
    let parent = destination
        .parent()
        .ok_or_else(|| AppError::new("path", "导出位置缺少父目录"))?;
    let temp = tempfile::tempdir_in(parent)?;
    let output = temp.path().join("frame.png");
    let ffmpeg = ffmpeg_binary()?;
    if (!last_before && time >= duration - 0.05) || (last_before && time >= duration) {
        // Seeking to the container duration returns no frame. Decode the tail
        // and let image2 update the same temporary PNG with the last frame.
        let tail = format_seconds(duration.min(0.5));
        run(
            &ffmpeg,
            &[
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-sseof",
                &format!("-{tail}"),
                "-i",
                path_arg(&source)?,
                "-map",
                "0:v:0",
                "-an",
                "-vsync",
                "0",
                "-c:v",
                "png",
                "-f",
                "image2",
                "-update",
                "1",
                path_arg(&output)?,
            ],
        )?;
    } else if last_before {
        // Decode through the selected out point and keep the last decoded frame.
        // A single-frame seek would select the first frame after that point.
        let position = format_seconds(time);
        run(
            &ffmpeg,
            &[
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-i",
                path_arg(&source)?,
                "-to",
                &position,
                "-map",
                "0:v:0",
                "-an",
                "-vsync",
                "0",
                "-c:v",
                "png",
                "-f",
                "image2",
                "-update",
                "1",
                path_arg(&output)?,
            ],
        )?;
    } else {
        let position = format_seconds(time);
        run(
            &ffmpeg,
            &[
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-i",
                path_arg(&source)?,
                "-ss",
                &position,
                "-map",
                "0:v:0",
                "-an",
                "-frames:v",
                "1",
                "-c:v",
                "png",
                "-f",
                "image2",
                path_arg(&output)?,
            ],
        )?;
    }
    let bytes =
        fs::read(&output).map_err(|_| AppError::new("ffmpeg", "未能提取该时间点的画面帧"))?;
    if bytes.is_empty() {
        return Err(AppError::new("ffmpeg", "未能提取该时间点的画面帧"));
    }
    storage::atomic_write(&destination, &bytes, true)
}

fn validate_frame_destination(root: &Path, destination: &Path) -> Result<PathBuf> {
    if !destination.is_absolute()
        || destination
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
            != Some("png")
    {
        return Err(AppError::new("path", "请选择项目外的 PNG 文件保存位置"));
    }
    let parent = destination
        .parent()
        .ok_or_else(|| AppError::new("path", "导出位置缺少父目录"))?;
    let parent = fs::canonicalize(parent)?;
    if !parent.is_dir() || parent.starts_with(root) {
        return Err(AppError::new("path", "导出位置必须在当前项目之外"));
    }
    let name = destination
        .file_name()
        .ok_or_else(|| AppError::new("path", "导出文件名无效"))?;
    storage::validate_name(&name.to_string_lossy())?;
    let output = parent.join(name);
    if output.exists() {
        return Err(AppError::new("conflict", "目标文件已存在，请另选文件名"));
    }
    Ok(output)
}

pub fn merge_output_name(document: &Path, timestamp: &str) -> String {
    if let Some(number) = crate::naming::episode_number(document) {
        format!("{number} merge_{timestamp}.mp4")
    } else {
        format!("merge_{timestamp}.mp4")
    }
}

pub fn concat_videos(root: &Path, document: &str, references: &[String]) -> Result<String> {
    if references.is_empty() {
        return Err(AppError::new("input", "请至少选择一个分镜视频"));
    }
    let mut sources = Vec::with_capacity(references.len());
    for reference in references {
        sources.push(resolve_project_video(root, document, reference)?);
    }
    let doc = storage::document_path(root, document, true)?;
    let parent = doc
        .parent()
        .ok_or_else(|| AppError::new("path", "文档缺少父目录"))?;
    let timestamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut filename = merge_output_name(&doc, &timestamp);
    if parent.join(&filename).exists() {
        filename = merge_output_name(
            &doc,
            &format!("{}-{}", timestamp, Local::now().format("%3f")),
        );
    }
    let destination = parent.join(&filename);
    storage::validate_name(&filename)?;
    let mut clips = Vec::with_capacity(sources.len());
    for path in &sources {
        clips.push(probe_clip(path)?);
    }
    let width = even_dim(clips.iter().map(|clip| clip.width).max().unwrap_or(0));
    let height = even_dim(clips.iter().map(|clip| clip.height).max().unwrap_or(0));
    if width < 2 || height < 2 {
        return Err(AppError::new("media", "无法读取视频尺寸"));
    }
    let fps = clips
        .first()
        .map(|clip| clip.fps.clone())
        .unwrap_or_else(|| "24".into());
    let temp = parent.join(format!(".~dc-merge-{timestamp}.mp4"));
    if let Err(error) = run_concat_filter(&sources, &clips, width, height, &fps, &temp) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if !temp.is_file() {
        return Err(AppError::new("ffmpeg", "合并未写出文件"));
    }
    storage::replace_file_from(&destination, &temp)?;
    let _ = fs::remove_file(&temp);
    Ok(filename)
}

/// Concatenate episode videos directly into `<episode_dir>/<output_filename>`.
pub fn concat_episode_videos(
    root: &Path,
    document: &str,
    references: &[String],
    output_filename: &str,
) -> Result<String> {
    if references.is_empty() {
        return Err(AppError::new("input", "请至少选择一个分镜视频"));
    }
    storage::validate_name(output_filename)?;
    let mut sources = Vec::with_capacity(references.len());
    for reference in references {
        sources.push(resolve_project_video(root, document, reference)?);
    }
    let doc = storage::document_path(root, document, true)?;
    let parent = doc
        .parent()
        .ok_or_else(|| AppError::new("path", "文档缺少父目录"))?;
    let destination = parent.join(output_filename);
    let mut clips = Vec::with_capacity(sources.len());
    for path in &sources {
        clips.push(probe_clip(path)?);
    }
    let width = even_dim(clips.iter().map(|clip| clip.width).max().unwrap_or(0));
    let height = even_dim(clips.iter().map(|clip| clip.height).max().unwrap_or(0));
    if width < 2 || height < 2 {
        return Err(AppError::new("media", "无法读取视频尺寸"));
    }
    let fps = clips
        .first()
        .map(|clip| clip.fps.clone())
        .unwrap_or_else(|| "24".into());
    let timestamp = Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
    let temp = parent.join(format!(".~dc-merge-{timestamp}.mp4"));
    if let Err(error) = run_concat_filter(&sources, &clips, width, height, &fps, &temp) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if !temp.is_file() {
        return Err(AppError::new("ffmpeg", "合并未写出文件"));
    }
    storage::replace_file_from(&destination, &temp)?;
    let _ = fs::remove_file(&temp);
    Ok(output_filename.to_owned())
}

/// Decode any FFmpeg-supported audio file to mono signed 16-bit PCM samples for lip-sync RMS analysis.
pub fn decode_audio_pcm_s16le(path: &Path, sample_rate: u32) -> Result<Vec<i16>> {
    if !path.is_file() {
        return Err(AppError::new("media", "音频文件不存在"));
    }
    let rate_str = sample_rate.max(8000).to_string();
    let mut command = Command::new(ffmpeg_binary()?);
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-i",
        path_arg(path)?,
        "-ac",
        "1",
        "-ar",
        &rate_str,
        "-f",
        "s16le",
        "pipe:1",
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|e| AppError::new("ffmpeg", format!("无法启动 FFmpeg：{e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::new(
            "ffmpeg",
            format!("音频解码失败：{}", stderr.trim()),
        ));
    }
    let bytes = output.stdout;
    let mut samples = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        samples.push(i16::from_le_bytes([chunk[0], chunk[1]]));
    }
    Ok(samples)
}

#[derive(Clone, Debug)]
pub struct AudioTrackMix {
    pub path: PathBuf,
    pub start_offset_sec: f64,
}

/// Mux one or more time-aligned TTS dialogue tracks onto a shot video inside `<episode_dir>/`.
pub fn mux_shot_audio(
    root: &Path,
    document: &str,
    video_ref: &str,
    tracks: &[AudioTrackMix],
    output_rel: &str,
) -> Result<String> {
    let source = resolve_project_video(root, document, video_ref)?;
    let doc = storage::document_path(root, document, true)?;
    let doc_parent = doc
        .parent()
        .ok_or_else(|| AppError::new("path", "文档缺少父目录"))?;
    let rel = Path::new(output_rel);
    if rel.as_os_str().is_empty() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(AppError::new("path", "输出路径必须是分集目录内的相对路径"));
    }
    for part in rel.components() {
        storage::validate_name(&part.as_os_str().to_string_lossy())?;
    }
    let destination = doc_parent.join(rel);
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
        if !fs::canonicalize(parent)?.starts_with(root) {
            return Err(AppError::new("path", "输出路径超出项目目录"));
        }
    }
    let valid_tracks: Vec<&AudioTrackMix> = tracks.iter().filter(|t| t.path.is_file()).collect();
    if valid_tracks.is_empty() {
        storage::replace_file_from(&destination, &source)?;
        return Ok(output_rel.replace('\\', "/"));
    }

    let duration = probe_duration(&source)?.max(0.1);
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
        "-i".into(),
        path_arg(&source)?.to_string(),
    ];
    for track in &valid_tracks {
        args.push("-i".into());
        args.push(path_arg(&track.path)?.to_string());
    }
    let mut filter_parts = Vec::with_capacity(valid_tracks.len() + 1);
    let mut mix_inputs = String::new();
    for (i, track) in valid_tracks.iter().enumerate() {
        let input_idx = i + 1;
        let delay_ms = (track.start_offset_sec.max(0.0) * 1000.0).round() as u64;
        filter_parts.push(format!(
            "[{input_idx}:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,adelay={delay_ms}|{delay_ms}[a{i}]"
        ));
        mix_inputs.push_str(&format!("[a{i}]"));
    }
    if valid_tracks.len() == 1 {
        filter_parts.push(format!(
            "[a0]apad=whole_dur={}[aout]",
            format_seconds(duration)
        ));
    } else {
        filter_parts.push(format!(
            "{mix_inputs}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0,apad=whole_dur={}[aout]",
            valid_tracks.len(),
            format_seconds(duration)
        ));
    }
    let temp = destination.with_file_name(format!(
        ".~dc-mux-{}.mp4",
        Local::now().format("%Y%m%d-%H%M%S-%3f")
    ));
    args.extend([
        "-filter_complex".into(),
        filter_parts.join(";"),
        "-map".into(),
        "0:v:0".into(),
        "-map".into(),
        "[aout]".into(),
        "-c:v".into(),
        "copy".into(),
        "-c:a".into(),
        "aac".into(),
        "-ar".into(),
        "48000".into(),
        "-ac".into(),
        "2".into(),
        "-b:a".into(),
        "192k".into(),
        "-shortest".into(),
        "-movflags".into(),
        "+faststart".into(),
        path_arg(&temp)?.to_string(),
    ]);
    if let Err(err) = run_strings(&ffmpeg_binary()?, &args) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    if !temp.is_file() {
        return Err(AppError::new("ffmpeg", "混音未写出文件"));
    }
    storage::replace_file_from(&destination, &temp)?;
    let _ = fs::remove_file(&temp);
    Ok(output_rel.replace('\\', "/"))
}

/// Encode a numbered PNG frame sequence (e.g. `frame_%04d.png`) into an H.264 MP4 clip.
pub fn encode_image_sequence(
    frames_dir: &Path,
    pattern: &str,
    fps: u32,
    start_number: u32,
    output_path: &Path,
) -> Result<()> {
    if !frames_dir.is_dir() {
        return Err(AppError::new("ffmpeg", "帧序列目录不存在"));
    }
    let input_pattern = frames_dir.join(pattern);
    let fps_str = fps.max(1).to_string();
    let start_str = start_number.to_string();
    let temp = output_path.with_file_name(format!(
        ".~dc-seq-{}.mp4",
        Local::now().format("%Y%m%d-%H%M%S-%3f")
    ));
    let args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
        "-framerate".into(),
        fps_str,
        "-start_number".into(),
        start_str,
        "-i".into(),
        path_arg(&input_pattern)?.to_string(),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "medium".into(),
        "-crf".into(),
        "18".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-profile:v".into(),
        "high".into(),
        "-colorspace".into(),
        "bt709".into(),
        "-color_primaries".into(),
        "bt709".into(),
        "-color_trc".into(),
        "bt709".into(),
        "-movflags".into(),
        "+faststart".into(),
        path_arg(&temp)?.to_string(),
    ];
    if let Err(err) = run_strings(&ffmpeg_binary()?, &args) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    if !temp.is_file() {
        return Err(AppError::new("ffmpeg", "帧序列封装 MP4 失败"));
    }
    storage::replace_file_from(output_path, &temp)?;
    let _ = fs::remove_file(&temp);
    Ok(())
}

#[derive(Clone, Debug)]
struct ClipInfo {
    width: i64,
    height: i64,
    fps: String,
    has_audio: bool,
    duration: f64,
}

fn probe_clip(path: &Path) -> Result<ClipInfo> {
    let output = run(
        &ffprobe_binary()?,
        &[
            "-v",
            "error",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
            path_arg(path)?,
        ],
    )?;
    parse_clip(&output)
}

fn parse_clip(json: &str) -> Result<ClipInfo> {
    let value: Value =
        serde_json::from_str(json).map_err(|_| AppError::new("ffmpeg", "无法读取视频信息"))?;
    let streams = value
        .get("streams")
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::new("ffmpeg", "无法读取视频信息"))?;
    let video = streams
        .iter()
        .find(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("video"))
        .ok_or_else(|| AppError::new("media", "文件没有视频轨"))?;
    let width = video.get("width").and_then(Value::as_i64).unwrap_or(0);
    let height = video.get("height").and_then(Value::as_i64).unwrap_or(0);
    let fps = sanitize_fps(
        video
            .get("avg_frame_rate")
            .and_then(Value::as_str)
            .unwrap_or(""),
    );
    let has_audio = streams
        .iter()
        .any(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("audio"));
    let duration = parse_duration(json).unwrap_or(0.1);
    if width < 2 || height < 2 {
        return Err(AppError::new("media", "无法读取视频尺寸"));
    }
    Ok(ClipInfo {
        width,
        height,
        fps,
        has_audio,
        duration,
    })
}

fn sanitize_fps(value: &str) -> String {
    if !value.is_empty() && value != "0/0" && value.chars().all(|c| c.is_ascii_digit() || c == '/')
    {
        value.to_string()
    } else {
        "24".into()
    }
}

fn even_dim(value: i64) -> i64 {
    let value = value.max(2);
    value - (value % 2)
}

fn build_concat_filter(clips: &[ClipInfo], width: i64, height: i64, fps: &str) -> String {
    let n = clips.len();
    let mut parts = Vec::with_capacity(n * 2 + 1);
    let mut concat_in = String::new();
    for (index, clip) in clips.iter().enumerate() {
        parts.push(format!(
            "[{index}:v]fps={fps},scale={width}:{height}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,format=yuv420p,setsar=1,setpts=PTS-STARTPTS[v{index}]"
        ));
        if clip.has_audio {
            parts.push(format!(
                "[{index}:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,asetpts=PTS-STARTPTS[a{index}]"
            ));
        } else {
            parts.push(format!(
                "anullsrc=r=48000:cl=stereo,atrim=duration={},asetpts=PTS-STARTPTS[a{index}]",
                format_seconds(clip.duration.max(0.1))
            ));
        }
        concat_in.push_str(&format!("[v{index}][a{index}]"));
    }
    parts.push(format!("{concat_in}concat=n={n}:v=1:a=1[vout][aout]"));
    parts.join(";")
}

fn run_concat_filter(
    sources: &[PathBuf],
    clips: &[ClipInfo],
    width: i64,
    height: i64,
    fps: &str,
    output: &Path,
) -> Result<String> {
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
    ];
    for path in sources {
        args.push("-i".into());
        args.push(path_arg(path)?.to_string());
    }
    args.extend([
        "-filter_complex".into(),
        build_concat_filter(clips, width, height, fps),
        "-map".into(),
        "[vout]".into(),
        "-map".into(),
        "[aout]".into(),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "slow".into(),
        "-crf".into(),
        "18".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-profile:v".into(),
        "high".into(),
        "-colorspace".into(),
        "bt709".into(),
        "-color_primaries".into(),
        "bt709".into(),
        "-color_trc".into(),
        "bt709".into(),
        "-c:a".into(),
        "aac".into(),
        "-ar".into(),
        "48000".into(),
        "-ac".into(),
        "2".into(),
        "-b:a".into(),
        "192k".into(),
        "-movflags".into(),
        "+faststart".into(),
        path_arg(output)?.to_string(),
    ]);
    run_strings(&ffmpeg_binary()?, &args)
}

fn run_strings(binary: &Path, args: &[String]) -> Result<String> {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run(binary, &refs)
}

fn resolve_project_video(root: &Path, document: &str, reference: &str) -> Result<PathBuf> {
    let doc = storage::document_path(root, document, true)?;
    let value = reference
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>');
    let rel = Path::new(value);
    if value.is_empty()
        || rel.as_os_str().is_empty()
        || rel.is_absolute()
        || value.contains("://")
        || value.starts_with("\\\\")
        || value.starts_with("//")
        || rel.components().any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(AppError::new(
            "path",
            "只能处理文档旁的项目内视频，不会改写 Markdown",
        ));
    }
    for part in rel.components() {
        let name = part.as_os_str().to_string_lossy();
        storage::validate_name(&name)?;
    }
    let extension = rel
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if extension != "mp4" {
        return Err(AppError::new("media", "目前仅支持处理 MP4"));
    }
    let destination = doc
        .parent()
        .ok_or_else(|| AppError::new("path", "文档缺少父目录"))?
        .join(rel);
    let canonical = fs::canonicalize(&destination)
        .map_err(|_| AppError::new("media", format!("视频不存在：{value}")))?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err(AppError::new("path", "路径超出项目目录"));
    }
    if fs::symlink_metadata(&destination)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(AppError::new("path", "不写入链接文件"));
    }
    Ok(canonical)
}

fn ffmpeg_binary() -> Result<PathBuf> {
    tool_binary("ffmpeg")
}

fn ffprobe_binary() -> Result<PathBuf> {
    tool_binary("ffprobe")
}

fn tool_binary(name: &str) -> Result<PathBuf> {
    let env_key = format!("DRAMACRAFT_{}", name.to_ascii_uppercase());
    if let Ok(value) = env::var(&env_key) {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Ok(path);
        }
    }
    for dir in search_dirs() {
        for candidate in sidecar_names(name) {
            let path = dir.join(candidate);
            if path.is_file() {
                return Ok(path);
            }
        }
    }
    Err(AppError::new(
        "ffmpeg",
        "未找到打包的 FFmpeg，请先运行 npm run ffmpeg:download",
    ))
}

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.to_path_buf());
            if dir.file_name().is_some_and(|name| name == "deps") {
                if let Some(parent) = dir.parent() {
                    dirs.push(parent.to_path_buf());
                }
            }
        }
    }
    #[cfg(debug_assertions)]
    {
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries"));
    }
    dirs
}

fn sidecar_names(name: &str) -> Vec<String> {
    vec![
        format!("{name}.exe"),
        name.to_string(),
        format!("{name}-x86_64-pc-windows-msvc.exe"),
        format!("{name}-aarch64-pc-windows-msvc.exe"),
    ]
}

fn path_arg(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or_else(|| AppError::new("path", "路径不是有效 UTF-8"))
}

fn format_seconds(value: f64) -> String {
    format!("{value:.3}")
}

fn parse_duration(json: &str) -> Result<f64> {
    let value: Value =
        serde_json::from_str(json).map_err(|_| AppError::new("ffmpeg", "无法读取视频时长"))?;
    let parsed = match value.pointer("/format/duration") {
        Some(Value::String(text)) => text.parse::<f64>().ok(),
        Some(Value::Number(number)) => number.as_f64(),
        _ => None,
    };
    parsed
        .filter(|item| item.is_finite() && *item > 0.0)
        .ok_or_else(|| AppError::new("ffmpeg", "无法读取视频时长"))
}

fn run(binary: &Path, args: &[&str]) -> Result<String> {
    let mut command = Command::new(binary);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|e| AppError::new("ffmpeg", format!("无法启动 FFmpeg：{e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr = stderr.trim();
        return Err(AppError::new(
            "ffmpeg",
            if stderr.is_empty() {
                format!("FFmpeg 失败（状态 {}）", output.status)
            } else {
                format!("FFmpeg 失败：{stderr}")
            },
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
pub(crate) fn write_test_clip(path: &Path, seconds: u8) -> bool {
    write_test_clip_with(path, seconds, "yuv420p", None)
}

#[cfg(test)]
fn write_test_clip_with(path: &Path, seconds: u8, pix_fmt: &str, profile: Option<&str>) -> bool {
    let Ok(ffmpeg) = ffmpeg_binary() else {
        return false;
    };
    let duration = seconds.to_string();
    let video = format!("color=c=black:s=320x240:d={duration}");
    let audio = format!("sine=f=440:d={duration}");
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        video,
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        audio,
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "veryfast".into(),
        "-pix_fmt".into(),
        pix_fmt.to_string(),
    ];
    if let Some(profile) = profile {
        args.push("-profile:v".into());
        args.push(profile.to_string());
    }
    args.extend([
        "-c:a".into(),
        "aac".into(),
        "-shortest".into(),
        path_arg(path).unwrap().to_string(),
    ]);
    run_strings(&ffmpeg, &args).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_inverted_or_tiny_ranges() {
        assert_eq!(validate_trim(2.0, 1.0, 5.0).unwrap_err().code, "input");
        assert_eq!(validate_trim(0.0, 0.05, 5.0).unwrap_err().code, "input");
        let (start, end) = validate_trim(-1.0, 5.2, 5.0).unwrap();
        assert_eq!(start, 0.0);
        assert!((end - 5.0).abs() < 1e-9);
    }

    #[test]
    fn overwrites_mp4_keeps_name_and_leaves_markdown_untouched() {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        let markdown = root.join("01 中文.md");
        let video = root.join("S001_测试.mp4");
        let original_md = "# 一集\n\n视频文件名：S001_测试.mp4\n";
        fs::write(&markdown, original_md).unwrap();
        if !write_test_clip(&video, 3) {
            panic!("未找到打包的 FFmpeg，请先运行 npm run ffmpeg:download");
        }
        let before = fs::metadata(&video).unwrap().len();
        trim_video(&root, "01 中文.md", "S001_测试.mp4", 0.4, 1.6).unwrap();
        let after = fs::metadata(&video).unwrap().len();
        assert!(video.is_file());
        assert_ne!(before, after);
        let leftovers: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".mp4")
            })
            .collect();
        assert_eq!(leftovers.len(), 1);
        assert_eq!(fs::read_to_string(markdown).unwrap(), original_md);
        let duration = probe_duration(&video).unwrap();
        assert!(duration > 0.9 && duration < 1.5, "{duration}");
    }

    #[test]
    fn exports_selected_and_last_frame_outside_project_without_changing_source() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        let export_dir = temp.path().join("exports");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&export_dir).unwrap();
        let root = fs::canonicalize(root).unwrap();
        let markdown = root.join("01.md");
        let video = root.join("S001.mp4");
        fs::write(&markdown, "# 原稿\n").unwrap();
        assert!(write_test_clip(&video, 3), "未找到打包的 FFmpeg");
        let original = fs::read(&video).unwrap();
        let duration = probe_duration(&video).unwrap();
        for (time, filename) in [(0.4, "selected.png"), (3.0, "last.png")] {
            let destination = export_dir.join(filename);
            export_frame(
                &root,
                "01.md",
                "S001.mp4",
                time,
                path_arg(&destination).unwrap(),
            )
            .unwrap();
            assert!(fs::read(&destination)
                .unwrap()
                .starts_with(b"\x89PNG\r\n\x1a\n"));
        }
        let tail = export_dir.join("tail.png");
        export_tail_frame(
            &root,
            "01.md",
            "S001.mp4",
            duration,
            path_arg(&tail).unwrap(),
        )
        .unwrap();
        assert_eq!(
            fs::read(tail).unwrap(),
            fs::read(export_dir.join("last.png")).unwrap()
        );
        assert_eq!(fs::read(video).unwrap(), original);
        assert_eq!(fs::read_to_string(markdown).unwrap(), "# 原稿\n");
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }

    #[test]
    fn tail_frame_uses_last_frame_before_selected_out_point() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        let export_dir = temp.path().join("exports");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&export_dir).unwrap();
        let root = fs::canonicalize(root).unwrap();
        fs::write(root.join("01.md"), "# 原稿\n").unwrap();
        let video = root.join("S001.mp4");
        run(
            &ffmpeg_binary().unwrap(),
            &[
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=64x64:r=10:d=3",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                path_arg(&video).unwrap(),
            ],
        )
        .unwrap();
        let tail = export_dir.join("tail.png");
        let expected = export_dir.join("expected.png");
        let later = export_dir.join("later.png");
        export_tail_frame(&root, "01.md", "S001.mp4", 1.0, path_arg(&tail).unwrap()).unwrap();
        export_frame(
            &root,
            "01.md",
            "S001.mp4",
            0.9,
            path_arg(&expected).unwrap(),
        )
        .unwrap();
        export_frame(&root, "01.md", "S001.mp4", 1.5, path_arg(&later).unwrap()).unwrap();
        assert_eq!(fs::read(&tail).unwrap(), fs::read(&expected).unwrap());
        assert_ne!(fs::read(&expected).unwrap(), fs::read(&later).unwrap());
        assert_eq!(fs::read_to_string(root.join("01.md")).unwrap(), "# 原稿\n");
    }

    #[test]
    fn frame_export_rejects_project_destinations_and_existing_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        fs::create_dir(&root).unwrap();
        let root = fs::canonicalize(root).unwrap();
        assert_eq!(
            validate_frame_destination(&root, &root.join("frame.png"))
                .unwrap_err()
                .code,
            "path"
        );
        let existing = temp.path().join("frame.png");
        fs::write(&existing, b"keep").unwrap();
        assert_eq!(
            validate_frame_destination(&root, &existing)
                .unwrap_err()
                .code,
            "conflict"
        );
        assert_eq!(fs::read(existing).unwrap(), b"keep");
    }

    #[test]
    fn rejects_path_escape_and_non_mp4() {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        fs::write(root.join("01.md"), "# t\n").unwrap();
        assert_eq!(
            trim_video(&root, "01.md", "../out.mp4", 0.0, 1.0)
                .unwrap_err()
                .code,
            "path"
        );
        fs::write(root.join("note.txt"), "nope").unwrap();
        assert_eq!(
            trim_video(&root, "01.md", "note.txt", 0.0, 1.0)
                .unwrap_err()
                .code,
            "media"
        );
    }

    #[test]
    fn parse_duration_reads_json_string() {
        let duration = parse_duration(r#"{"format":{"duration":"4.800"}}"#).unwrap();
        assert!((duration - 4.8).abs() < 1e-9);
    }

    #[test]
    fn concat_filter_normalizes_mixed_audio_and_pixel_format() {
        let clips = [
            ClipInfo {
                width: 864,
                height: 480,
                fps: "24/1".into(),
                has_audio: true,
                duration: 6.5,
            },
            ClipInfo {
                width: 864,
                height: 480,
                fps: "24/1".into(),
                has_audio: false,
                duration: 5.0,
            },
        ];
        let filter = build_concat_filter(&clips, 864, 480, "24/1");
        assert!(filter.contains("format=yuv420p"));
        assert!(filter.contains("anullsrc"));
        assert!(filter.contains("concat=n=2:v=1:a=1[vout][aout]"));
        assert!(!filter.contains("-c copy"));
    }

    #[test]
    fn parse_clip_reads_10bit_and_audio() {
        let clip = parse_clip(
            r#"{
              "streams":[
                {"codec_type":"video","width":864,"height":480,"avg_frame_rate":"24/1","pix_fmt":"yuv420p10le"},
                {"codec_type":"audio","codec_name":"aac"}
              ],
              "format":{"duration":"6.583"}
            }"#,
        )
        .unwrap();
        assert_eq!(clip.width, 864);
        assert_eq!(clip.height, 480);
        assert_eq!(clip.fps, "24/1");
        assert!(clip.has_audio);
        assert!((clip.duration - 6.583).abs() < 1e-9);
    }

    #[test]
    fn merge_output_uses_episode_number() {
        assert_eq!(
            merge_output_name(Path::new("01 重生归来.md"), "20260917-123045"),
            "0001 merge_20260917-123045.mp4"
        );
        assert_eq!(
            merge_output_name(Path::new("123 重生归来.md"), "20260917-123045"),
            "0123 merge_20260917-123045.mp4"
        );
        assert_eq!(
            merge_output_name(Path::new("大纲.md"), "20260917-123045"),
            "merge_20260917-123045.mp4"
        );
    }

    #[test]
    fn concatenates_selected_clips_without_touching_markdown() {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        let markdown = root.join("01 中文.md");
        let original_md = "# 一集\n";
        fs::write(&markdown, original_md).unwrap();
        let first = root.join("S001.mp4");
        let second = root.join("S002.mp4");
        if !write_test_clip(&first, 1) || !write_test_clip(&second, 1) {
            panic!("未找到打包的 FFmpeg，请先运行 npm run ffmpeg:download");
        }
        let filename =
            concat_videos(&root, "01 中文.md", &["S001.mp4".into(), "S002.mp4".into()]).unwrap();
        assert!(filename.starts_with("0001 merge_"));
        assert!(filename.ends_with(".mp4"));
        let output = root.join(&filename);
        assert!(output.is_file());
        assert_eq!(fs::read_to_string(markdown).unwrap(), original_md);
        let duration = probe_duration(&output).unwrap();
        assert!(duration > 1.5 && duration < 2.8, "{duration}");
        let info = probe_video_csv(&output, "stream=pix_fmt,profile");
        assert!(info.contains("yuv420p"), "{info}");
        assert!(!info.contains("10"), "{info}");
        let leftovers: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.ends_with(".mp4") || name.contains("concat")
            })
            .collect();
        assert_eq!(leftovers.len(), 3, "{leftovers:?}");
    }

    #[test]
    fn concatenates_mixed_8bit_and_10bit_to_yuv420p() {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        let markdown = root.join("01 中文.md");
        fs::write(&markdown, "# 一集\n").unwrap();
        let first = root.join("S001.mp4");
        let second = root.join("S002.mp4");
        if !write_test_clip_with(&first, 1, "yuv420p10le", Some("high10")) {
            panic!("无法写出 10-bit 测试片，请确认打包的 FFmpeg 支持 libx264 10-bit");
        }
        if !write_test_clip(&second, 1) {
            panic!("未找到打包的 FFmpeg，请先运行 npm run ffmpeg:download");
        }
        let filename =
            concat_videos(&root, "01 中文.md", &["S001.mp4".into(), "S002.mp4".into()]).unwrap();
        let output = root.join(&filename);
        let info = probe_video_csv(&output, "stream=pix_fmt,profile");
        assert!(info.contains("yuv420p"), "{info}");
        assert!(!info.contains("yuv420p10"), "{info}");
        let duration = probe_duration(&output).unwrap();
        assert!(duration > 1.5 && duration < 2.8, "{duration}");
    }

    fn probe_video_csv(path: &Path, entries: &str) -> String {
        run(
            &ffprobe_binary().unwrap(),
            &[
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                entries,
                "-of",
                "csv=p=0",
                path_arg(path).unwrap(),
            ],
        )
        .unwrap()
    }
}
