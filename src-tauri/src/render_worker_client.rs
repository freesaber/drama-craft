use crate::{
    db::{self, RenderJobRecord},
    episodes, prefs,
    storage::{self, AppError, Result},
};
use chrono::{Local, SecondsFormat};
use reqwest::{header, Client};
use serde_json::Value;
use std::{fs, path::Path};
use uuid::Uuid;

fn now_iso() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

fn build_client(authorization: &str) -> Result<Client> {
    let mut headers = header::HeaderMap::new();
    if !authorization.trim().is_empty() {
        headers.insert(
            header::AUTHORIZATION,
            header::HeaderValue::from_str(authorization.trim())
                .map_err(|_| AppError::new("config", "Authorization 内容无效"))?,
        );
    }
    Client::builder()
        .default_headers(headers)
        .no_proxy()
        .build()
        .map_err(|e| AppError::new("network", e.to_string()))
}

fn resolve_query_url(template: &str, task_id: &str) -> String {
    let trimmed = template.trim();
    if trimmed.contains("{task_id}") {
        trimmed.replace("{task_id}", task_id)
    } else {
        format!("{}/{}", trimmed.trim_end_matches('/'), task_id)
    }
}

/// Generic HTTP remote Blender render worker client.
/// Works with ANY user-configured GPU server (AutoDL / RunPod / self-hosted RTX PC / etc.)
/// that exposes the companion `blender_render_worker.py` submit/result contract.
pub async fn submit_bundle(
    root: &Path,
    route: &prefs::ResolvedRoute,
    bundle_zip_path: &Path,
    mut record: RenderJobRecord,
) -> Result<RenderJobRecord> {
    if !route.profile.is_executable() {
        return Err(AppError::new(
            "config",
            format!(
                "渲染路由「{}」尚未配置可用的 submitUrl 或暂未实现适配器",
                route.profile.name
            ),
        ));
    }
    if !bundle_zip_path.is_file() {
        return Err(AppError::new("render", "待上传的渲染包压缩文件不存在"));
    }
    let client = build_client(&route.authorization)?;
    let bytes = fs::read(bundle_zip_path)?;
    let filename = bundle_zip_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("bundle.zip")
        .to_owned();
    let safe_filename: String = filename
        .chars()
        .map(|ch| match ch {
            '"' | '\\' | '\r' | '\n' => '_',
            _ => ch,
        })
        .collect();
    let boundary = format!("----DramaCraft{}", Uuid::new_v4().simple());
    let mut body = Vec::with_capacity(bytes.len() + record.job_spec_json.len() + 512);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"task_id\"\r\n\r\n{}\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"job\"\r\nContent-Type: application/json\r\n\r\n{}\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"bundle\"; filename=\"{safe_filename}\"\r\nContent-Type: application/zip\r\n\r\n",
            record.task_id, record.job_spec_json
        )
        .as_bytes(),
    );
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let resp = client
        .post(route.profile.submit_url.trim())
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|e| AppError::new("network", format!("上传渲染包失败：{e}")))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    if !status.is_success() {
        record.status = "failed".into();
        record.error = Some(format!("渲染服务返回 {status}：{text}"));
        record.updated_at = now_iso();
        db::insert_render_job(root, &record)?;
        return Err(AppError::new(
            "api",
            record.error.clone().unwrap_or_default(),
        ));
    }
    let value: Value = serde_json::from_str(&text)
        .map_err(|_| AppError::new("api", format!("渲染服务返回非 JSON：{text}")))?;
    let data = value.get("data").unwrap_or(&value);
    let remote_task_id = data
        .get("task_id")
        .or_else(|| data.get("taskId"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(&record.task_id)
        .to_owned();
    let next_status = data
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("queued")
        .to_owned();

    // If the remote server assigned its own task_id, store record under that ID.
    record.task_id = remote_task_id;
    record.status = next_status;
    record.provider_id = Some(route.profile.provider_id.clone());
    record.profile_id = Some(route.profile.id.clone());
    record.submit_url = Some(route.profile.submit_url.clone());
    record.remote_url = data
        .get("result_url")
        .or_else(|| data.get("url"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    record.updated_at = now_iso();
    db::insert_render_job(root, &record)?;
    Ok(record)
}

pub async fn poll_render(
    root: &Path,
    prefs: &prefs::Preferences,
    task_id: &str,
) -> Result<RenderJobRecord> {
    let mut record = db::get_render_job(root, task_id)?;
    if db::is_terminal_status(&record.status) && record.local_file.is_some() {
        return Ok(record);
    }
    let dir_name = episodes::episode_selector_from_document(&record.document)
        .ok_or_else(|| AppError::new("render", "渲染任务缺少分集归属"))?
        .to_owned();
    let (_, ep_dir) = episodes::resolve_episode_dir(root, &dir_name)?;
    let route = prefs::resolve_render_route(prefs, record.profile_id.as_deref())?;
    if route.profile.query_url.trim().is_empty() {
        return Err(AppError::new("config", "渲染路由未配置查询地址 queryUrl"));
    }
    let client = build_client(&route.authorization)?;
    let endpoint = resolve_query_url(&route.profile.query_url, task_id);
    let resp = client
        .get(&endpoint)
        .send()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    let http_status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    if !http_status.is_success() {
        return Err(AppError::new(
            "api",
            format!("查询渲染状态失败 {http_status}：{text}"),
        ));
    }
    let value: Value = serde_json::from_str(&text)
        .map_err(|_| AppError::new("api", format!("渲染查询返回非 JSON：{text}")))?;
    let data = value.get("data").unwrap_or(&value);
    let status = data
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("running")
        .to_owned();
    let progress_frame = data
        .get("progress_frame")
        .or_else(|| data.get("frame"))
        .and_then(Value::as_u64)
        .unwrap_or(record.progress_frame as u64) as u32;
    let progress_total = data
        .get("progress_total")
        .or_else(|| data.get("total"))
        .and_then(Value::as_u64)
        .unwrap_or(record.progress_total as u64) as u32;
    let elapsed_ms = data
        .get("elapsed_ms")
        .and_then(Value::as_u64)
        .or(record.elapsed_ms);
    let remote_url = data
        .get("result_url")
        .or_else(|| data.get("url"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or(record.remote_url.clone());
    let blender_version = data
        .get("blender_version")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or(record.blender_version.clone());

    record.progress_frame = progress_frame;
    record.progress_total = progress_total;
    record.elapsed_ms = elapsed_ms;
    record.remote_url = remote_url.clone();
    record.blender_version = blender_version;

    if matches!(
        status.to_ascii_lowercase().as_str(),
        "completed" | "success" | "succeeded"
    ) && record.local_file.is_none()
    {
        let Some(url) = remote_url.as_deref() else {
            record.status = "download_failed".into();
            record.error = Some("远端渲染完成，但未返回结果下载链接".into());
            record.updated_at = now_iso();
            db::insert_render_job(root, &record)?;
            return Ok(record);
        };
        let dl = client
            .get(url)
            .send()
            .await
            .map_err(|e| AppError::new("download", e.to_string()))?;
        if !dl.status().is_success() {
            record.status = "download_failed".into();
            record.error = Some(format!("下载渲染结果失败：{}", dl.status()));
            record.updated_at = now_iso();
            db::insert_render_job(root, &record)?;
            return Ok(record);
        }
        let bytes = dl
            .bytes()
            .await
            .map_err(|e| AppError::new("download", e.to_string()))?;
        let out_dir = ep_dir.join("制作");
        fs::create_dir_all(&out_dir)?;
        let filename = format!(
            "{}_{}_{}.mp4",
            record.shot_id,
            record.tier,
            &record.task_id[..8.min(record.task_id.len())]
        );
        let rel_path = format!("制作/{filename}");
        storage::atomic_write(&out_dir.join(&filename), &bytes, false)?;
        record.local_file = Some(rel_path);
        record.status = "completed".into();
        record.finished_at = Some(now_iso());
        record.error = None;
        let _ = episodes::sync_render_to_manifest(root, &dir_name, &record);
    } else if matches!(
        status.to_ascii_lowercase().as_str(),
        "failed" | "error" | "cancelled"
    ) {
        record.status = status;
        record.error = data
            .get("error")
            .or_else(|| value.get("msg"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
            .or(Some("远端渲染失败".into()));
        record.finished_at = Some(now_iso());
        let _ = episodes::sync_render_to_manifest(root, &dir_name, &record);
    } else {
        record.status = status;
    }

    record.updated_at = now_iso();
    db::insert_render_job(root, &record)?;
    Ok(record)
}
