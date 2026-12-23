use crate::storage::{AppError, Result};
use reqwest::{header, Client};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderBalance {
    pub balance: String,
    pub platform: String,
}

pub fn format_bearer(token: &str) -> String {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let has_bearer = trimmed
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("bearer "));
    if has_bearer {
        trimmed.to_owned()
    } else {
        format!("Bearer {trimmed}")
    }
}

fn ret_code_string(value: &Value) -> String {
    match value.get("ret") {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn is_auth_or_expired_error(status: Option<reqwest::StatusCode>, ret: &str, errmsg: &str) -> bool {
    if matches!(
        status,
        Some(reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN)
    ) {
        return true;
    }
    if matches!(ret.trim(), "401" | "403") {
        return true;
    }
    let lower = errmsg.to_ascii_lowercase();
    [
        "expired",
        "unauthorized",
        "unauthenticated",
        "invalid token",
        "invalid key",
        "api key",
        "过期",
        "已失效",
        "密钥无效",
        "密钥错误",
        "鉴权",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn format_error(ret: &str, errmsg: &str, log_id: &str) -> String {
    let suffix = if log_id.is_empty() {
        String::new()
    } else {
        format!("（log_id: {log_id}）")
    };
    if errmsg.is_empty() {
        format!("小云雀接口返回错误 ret={ret}{suffix}")
    } else {
        format!("小云雀：{errmsg}{suffix}")
    }
}

pub async fn envelope(response: reqwest::Response) -> Result<Value> {
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    let parsed: Value = serde_json::from_str(&body).map_err(|_| {
        if is_auth_or_expired_error(Some(status), "", &body) {
            AppError::new(
                "auth",
                format!("小云雀鉴权失败（HTTP {status}），请更新密钥"),
            )
        } else {
            AppError::new("api", format!("小云雀返回非 JSON（HTTP {status}）：{body}"))
        }
    })?;
    let ret = ret_code_string(&parsed);
    let errmsg = parsed
        .get("errmsg")
        .or_else(|| parsed.get("msg"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let log_id = parsed
        .get("log_id")
        .and_then(Value::as_str)
        .unwrap_or_default();

    if !status.is_success() || (!ret.is_empty() && ret != "0" && !ret.eq_ignore_ascii_case("ok")) {
        if is_auth_or_expired_error(Some(status), &ret, errmsg) {
            return Err(AppError::new(
                "auth",
                format!("小云雀密钥已过期或无效，请在设置中更新（{errmsg}）"),
            ));
        }
        return Err(AppError::new("api", format_error(&ret, errmsg, log_id)));
    }
    Ok(parsed)
}

pub async fn query_credit_balance(base_url: &str, authorization: &str) -> Result<ProviderBalance> {
    let auth = format_bearer(authorization);
    if auth.is_empty() {
        return Err(AppError::new("config", "请先填写小云雀 API Key"));
    }
    let root = base_url.trim().trim_end_matches('/');
    let root = if root.is_empty() {
        "https://xyq.jianying.com"
    } else {
        root
    };
    let endpoint = format!("{root}/api/biz/v1/skill/get_credit_balance");
    let mut headers = header::HeaderMap::new();
    headers.insert(
        header::AUTHORIZATION,
        header::HeaderValue::from_str(&auth)
            .map_err(|_| AppError::new("config", "Authorization 内容无效"))?,
    );
    let client = Client::builder()
        .default_headers(headers)
        .no_proxy()
        .build()
        .map_err(|e| AppError::new("network", e.to_string()))?;
    let value = envelope(
        client
            .post(&endpoint)
            .header(header::ACCEPT, "application/json")
            .json(&json!({}))
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?,
    )
    .await?;
    let data = value.get("data").unwrap_or(&value);
    let balance = data
        .get("balance")
        .or_else(|| data.get("available_credit"))
        .or_else(|| data.get("credits"))
        .map(|v| match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .unwrap_or_else(|| "—".into());
    Ok(ProviderBalance {
        balance,
        platform: "xiaoyunque".into(),
    })
}
