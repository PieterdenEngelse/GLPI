//! This app's own login (backend/src/auth.rs). Off unless the backend has
//! GLPI_INV_LDAP_URL set, in which case `/api/me` answers 401 until someone
//! signs in.
use super::api_url;
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Me {
    /// False when the backend has no login configured: show everything.
    #[serde(default)]
    pub required: bool,
    pub username: Option<String>,
}

impl Me {
    pub fn signed_out(&self) -> bool {
        self.required && self.username.is_none()
    }
}

/// Who is signed in. 401 is an answer here, not an error: it is the
/// backend saying "login on, nobody signed in".
pub async fn fetch_me() -> Result<Me, String> {
    let r = reqwest::get(api_url("/api/me"))
        .await
        .map_err(|e| e.to_string())?;
    if r.status() == reqwest::StatusCode::UNAUTHORIZED || r.status().is_success() {
        return r.json::<Me>().await.map_err(|e| e.to_string());
    }
    Err(r.status().to_string())
}

/// Sign in. Ok with the name the backend accepted, or the message to show.
pub async fn login(username: &str, password: &str) -> Result<String, String> {
    let r = reqwest::Client::new()
        .post(api_url("/api/login"))
        .json(&serde_json::json!({ "username": username, "password": password }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = r.status();
    let v: serde_json::Value = r.json().await.unwrap_or_default();
    if status.is_success() {
        Ok(v.get("username")
            .and_then(|u| u.as_str())
            .unwrap_or(username)
            .to_string())
    } else {
        Err(v
            .get("error")
            .and_then(|e| e.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| status.to_string()))
    }
}

pub async fn logout() {
    let _ = reqwest::Client::new()
        .post(api_url("/api/logout"))
        .send()
        .await;
}
