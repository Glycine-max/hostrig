use crate::config::Config;
use crate::paths::DataPaths;
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const SCOPE: &str = "XboxLive.signin offline_access";
const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_AUTH_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_AUTH_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

const KEYRING_SERVICE: &str = "hostrig";
pub const PLACEHOLDER_MS_CLIENT_ID: &str = "00000000402b5328";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthAccount {
    pub uuid: String,
    pub username: String,
    pub last_used: String,
    #[serde(default)]
    pub refresh_token_inline: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Accounts {
    #[serde(default)]
    pub accounts: Vec<AuthAccount>,
    #[serde(default)]
    pub active_uuid: Option<String>,
}

impl Accounts {
    pub fn load(paths: &DataPaths) -> Result<Self> {
        if !paths.accounts.exists() {
            return Ok(Self::default());
        }
        let s = std::fs::read_to_string(&paths.accounts)?;
        Ok(toml::from_str(&s)?)
    }
    pub fn save(&self, paths: &DataPaths) -> Result<()> {
        let s = toml::to_string_pretty(self)?;
        std::fs::write(&paths.accounts, s)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&paths.accounts, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
    pub fn get(&self, uuid: &str) -> Option<&AuthAccount> {
        self.accounts.iter().find(|a| a.uuid == uuid)
    }
    pub fn upsert(&mut self, account: AuthAccount) {
        if let Some(existing) = self.accounts.iter_mut().find(|a| a.uuid == account.uuid) {
            *existing = account;
        } else {
            self.accounts.push(account);
        }
    }
    pub fn remove(&mut self, uuid: &str) -> bool {
        let before = self.accounts.len();
        self.accounts.retain(|a| a.uuid != uuid);
        if self.active_uuid.as_deref() == Some(uuid) {
            self.active_uuid = None;
        }
        self.accounts.len() != before
    }
}

#[derive(Debug, Deserialize)]
struct DeviceCodeResponse {
    user_code: String,
    device_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: u64,
}

#[derive(Debug, Deserialize)]
struct MsTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct MsTokenError {
    error: String,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XblResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XblDisplayClaims,
}

#[derive(Debug, Deserialize)]
struct XblDisplayClaims {
    xui: Vec<XblUserHash>,
}

#[derive(Debug, Deserialize)]
struct XblUserHash {
    uhs: String,
}

#[derive(Debug, Deserialize)]
struct McAuthResponse {
    access_token: String,
    expires_in: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct McProfile {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct LiveSession {
    pub uuid: String,
    pub username: String,
    pub mc_access_token: String,
}

#[derive(Debug, Clone)]
pub enum DeviceCodeUpdate {
    PromptUser {
        user_code: String,
        verification_uri: String,
        expires_in: u64,
    },
    Success(AuthAccount, String),
    Polling,
}

pub async fn start_device_code_flow(
    client: &Client,
    cfg: &Config,
    paths: &DataPaths,
    progress_tx: tokio::sync::mpsc::UnboundedSender<crate::async_msg::AsyncMsg>,
) -> Result<()> {
    if cfg.ms_client_id.trim().is_empty() {
        return Err(anyhow!(
            "Microsoft client ID is empty. Set one in Settings -> Microsoft client ID \
             (the bundled default 00000000402b5328 is the official Minecraft Launcher ID \
             and works out of the box, or register your own Azure app)."
        ));
    }

    let resp = client
        .post(DEVICE_CODE_URL)
        .form(&[("client_id", cfg.ms_client_id.as_str()), ("scope", SCOPE)])
        .send()
        .await?;
    let status = resp.status();
    let body_text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "device-code request failed (status {status}) — Microsoft response: {body_text}"
        ));
    }
    let device: DeviceCodeResponse = serde_json::from_str(&body_text)
        .with_context(|| format!("parsing device-code response: {body_text}"))?;

    let _ = progress_tx.send(crate::async_msg::AsyncMsg::AuthDeviceCode {
        user_code: device.user_code.clone(),
        verification_uri: device.verification_uri.clone(),
        expires_in: device.expires_in,
    });

    let deadline = std::time::Instant::now() + Duration::from_secs(device.expires_in);
    let mut interval = device.interval.max(1);

    loop {
        if std::time::Instant::now() > deadline {
            return Err(anyhow!("device code expired before user signed in"));
        }
        tokio::time::sleep(Duration::from_secs(interval)).await;

        let resp = client
            .post(TOKEN_URL)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", cfg.ms_client_id.as_str()),
                ("device_code", device.device_code.as_str()),
            ])
            .send()
            .await?;

        let status = resp.status();
        let body_text = resp.text().await?;

        if status.is_success() {
            let token: MsTokenResponse = serde_json::from_str(&body_text)?;
            let refresh = token.refresh_token.clone().ok_or_else(|| anyhow!("no refresh_token in MS response"))?;

            let session = exchange_ms_to_mc(client, &token.access_token).await?;
            let account = AuthAccount {
                uuid: session.uuid.clone(),
                username: session.username.clone(),
                last_used: chrono::Utc::now().to_rfc3339(),
                refresh_token_inline: None,
            };
            let storage = persist_refresh_token(cfg, paths, &account, &refresh)?;

            let _ = progress_tx.send(crate::async_msg::AsyncMsg::AuthDone(account));
            if matches!(storage, TokenStorage::File) {
                let _ = progress_tx.send(crate::async_msg::AsyncMsg::Toast(
                    "Signed in. No system keyring detected — refresh token stored in accounts.toml (chmod 600). Install gnome-keyring for OS-level encryption.".into()
                ));
            }
            return Ok(());
        }

        let err: MsTokenError = match serde_json::from_str(&body_text) {
            Ok(v) => v,
            Err(_) => return Err(anyhow!("MS token error (status {status}): {body_text}")),
        };
        match err.error.as_str() {
            "authorization_pending" => continue,
            "slow_down" => { interval += 5; continue; }
            "authorization_declined" => return Err(anyhow!("user declined the sign-in")),
            "expired_token" => return Err(anyhow!("device code expired before user signed in")),
            other => return Err(anyhow!("MS token error: {other}: {}", err.error_description.unwrap_or_default())),
        }
    }
}

pub async fn refresh_session(
    client: &Client,
    cfg: &Config,
    paths: &DataPaths,
    account: &AuthAccount,
) -> Result<LiveSession> {
    let refresh = load_refresh_token(cfg, paths, account)?;

    let token: MsTokenResponse = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", cfg.ms_client_id.as_str()),
            ("scope", SCOPE),
            ("refresh_token", refresh.as_str()),
        ])
        .send()
        .await?
        .error_for_status()
        .with_context(|| "refresh token rejected — try removing and re-adding the account")?
        .json()
        .await?;

    if let Some(new_refresh) = token.refresh_token.as_deref()
        && new_refresh != refresh
    {
        persist_refresh_token(cfg, paths, account, new_refresh)?;
    }

    exchange_ms_to_mc(client, &token.access_token).await
}

async fn exchange_ms_to_mc(client: &Client, ms_access_token: &str) -> Result<LiveSession> {
    let xbl_body = serde_json::json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={ms_access_token}")
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });
    let xbl_resp = client
        .post(XBL_AUTH_URL)
        .header("Accept", "application/json")
        .json(&xbl_body)
        .send()
        .await?;
    let xbl_status = xbl_resp.status();
    let xbl_body_text = xbl_resp.text().await.unwrap_or_default();
    if !xbl_status.is_success() {
        return Err(anyhow!("XBL auth failed (status {xbl_status}): {xbl_body_text}"));
    }
    let xbl: XblResponse = serde_json::from_str(&xbl_body_text)
        .with_context(|| format!("parsing XBL response: {xbl_body_text}"))?;
    let user_hash = xbl
        .display_claims
        .xui
        .iter()
        .next()
        .map(|x| x.uhs.clone())
        .ok_or_else(|| anyhow!("no XBL user hash returned"))?;

    let xsts_body = serde_json::json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl.token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });
    let xsts_resp = client
        .post(XSTS_AUTH_URL)
        .header("Accept", "application/json")
        .json(&xsts_body)
        .send()
        .await?;
    let xsts_status = xsts_resp.status();
    let xsts_body_text = xsts_resp.text().await.unwrap_or_default();
    if !xsts_status.is_success() {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&xsts_body_text)
            && let Some(xerr) = json.get("XErr").and_then(|v| v.as_u64())
        {
            let hint = match xerr {
                2148916233 => "this Microsoft account doesn't have an Xbox Live profile (sign in once at https://www.xbox.com to create one)",
                2148916235 => "Xbox Live is not available in your region",
                2148916236 | 2148916237 => "this account requires adult verification",
                2148916238 => "this is a child account; ask the parent to add it to a Family",
                _ => "Xbox Live authentication failed",
            };
            return Err(anyhow!("XSTS error {xerr}: {hint}"));
        }
        return Err(anyhow!("XSTS auth failed (status {xsts_status}): {xsts_body_text}"));
    }
    let xsts: XblResponse = serde_json::from_str(&xsts_body_text)
        .with_context(|| format!("parsing XSTS response: {xsts_body_text}"))?;
    let xsts_user_hash = xsts.display_claims.xui.into_iter().next().map(|x| x.uhs).unwrap_or(user_hash);

    let identity = format!("XBL3.0 x={xsts_user_hash};{}", xsts.token);
    let mc_resp = client
        .post(MC_AUTH_URL)
        .json(&serde_json::json!({ "identityToken": identity }))
        .send()
        .await?;
    let mc_status = mc_resp.status();
    let mc_body_text = mc_resp.text().await.unwrap_or_default();
    if !mc_status.is_success() {
        return Err(anyhow!(
            "Mojang login_with_xbox failed (status {mc_status}): {mc_body_text}"
        ));
    }
    let mc: McAuthResponse = serde_json::from_str(&mc_body_text)
        .with_context(|| format!("parsing Mojang auth response: {mc_body_text}"))?;

    let profile_resp = client
        .get(MC_PROFILE_URL)
        .bearer_auth(&mc.access_token)
        .send()
        .await?;
    let profile_status = profile_resp.status();
    let profile_body_text = profile_resp.text().await.unwrap_or_default();
    if !profile_status.is_success() {
        return Err(anyhow!(
            "Mojang profile fetch failed (status {profile_status}): {profile_body_text}"
        ));
    }
    let profile: McProfile = serde_json::from_str(&profile_body_text)
        .with_context(|| format!("parsing Mojang profile: {profile_body_text}"))?;

    Ok(LiveSession {
        uuid: hyphenate_uuid(&profile.id),
        username: profile.name,
        mc_access_token: mc.access_token,
    })
}

fn hyphenate_uuid(s: &str) -> String {
    if s.contains('-') || s.len() != 32 { return s.to_string(); }
    format!(
        "{}-{}-{}-{}-{}",
        &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32]
    )
}

fn keyring_user(uuid: &str) -> String {
    format!("ms-refresh-{uuid}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenStorage {
    Keyring,
    File,
}

fn try_keyring_set(uuid: &str, refresh: &str) -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, &keyring_user(uuid))?;
    entry.set_password(refresh)?;
    Ok(())
}

fn try_keyring_get(uuid: &str) -> Result<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, &keyring_user(uuid))?;
    Ok(entry.get_password()?)
}

pub fn persist_refresh_token(
    cfg: &Config,
    paths: &DataPaths,
    account: &AuthAccount,
    refresh: &str,
) -> Result<TokenStorage> {
    let mut accounts = Accounts::load(paths).unwrap_or_default();
    let mut a = account.clone();
    let storage = if cfg.use_keyring && try_keyring_set(&account.uuid, refresh).is_ok() {
        a.refresh_token_inline = None;
        TokenStorage::Keyring
    } else {
        a.refresh_token_inline = Some(refresh.to_string());
        TokenStorage::File
    };
    accounts.upsert(a);
    if accounts.active_uuid.is_none() {
        accounts.active_uuid = Some(account.uuid.clone());
    }
    accounts.save(paths)?;
    Ok(storage)
}

fn load_refresh_token(cfg: &Config, paths: &DataPaths, account: &AuthAccount) -> Result<String> {
    if cfg.use_keyring
        && let Ok(refresh) = try_keyring_get(&account.uuid)
    {
        return Ok(refresh);
    }
    let accounts = Accounts::load(paths)?;
    accounts
        .get(&account.uuid)
        .and_then(|a| a.refresh_token_inline.clone())
        .ok_or_else(|| anyhow!("no refresh token stored for {}", account.username))
}

pub fn delete_refresh_token(cfg: &Config, paths: &DataPaths, uuid: &str) -> Result<()> {
    let mut accounts = Accounts::load(paths).unwrap_or_default();
    accounts.remove(uuid);
    accounts.save(paths)?;
    if cfg.use_keyring
        && let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, &keyring_user(uuid))
    {
        let _ = entry.delete_credential();
    }
    Ok(())
}
