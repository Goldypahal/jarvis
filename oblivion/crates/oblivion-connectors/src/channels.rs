//! Channel Adapter SDK and inbound untrusted pairing/allowlist enforcement (`FR-064`–`FR-066`).

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

/// Supported messaging channel types.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    Telegram,
    Discord,
    Slack,
    WhatsApp,
    WebChat,
    Custom(String),
}

impl ChannelKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Telegram => "telegram",
            Self::Discord => "discord",
            Self::Slack => "slack",
            Self::WhatsApp => "whatsapp",
            Self::WebChat => "webchat",
            Self::Custom(s) => s.as_str(),
        }
    }
}

/// Errors returned by channel adapters and inbound policy checks.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ChannelError {
    #[error("peer '{peer_id}' on channel '{channel}' is not paired or allowlisted")]
    UnauthorizedPeer { channel: String, peer_id: String },
    #[error("group message ignored because bot was not mentioned")]
    GroupMentionRequired,
    #[error("invalid or expired pairing code")]
    InvalidPairingCode,
    #[error("malformed channel payload: {0}")]
    MalformedPayload(String),
}

/// Normalized inbound message from any messaging channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboundMessage {
    pub channel: ChannelKind,
    pub account_id: String,
    pub peer_id: String,
    pub is_group: bool,
    pub mentioned_bot: bool,
    pub text: String,
    pub untrusted: bool,
}

/// Normalized outbound message to any messaging channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboundMessage {
    pub channel: ChannelKind,
    pub peer_id: String,
    pub text: String,
    pub reply_to: Option<String>,
}

/// Authorized inbound context with isolated per-channel/account/peer session key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizedInbound {
    pub session_key: String,
    pub untrusted_source: String,
    pub text: String,
}

/// Enforces DM pairing, explicit peer allowlists, and group mention activation (`FR-065`, `FR-066`).
#[derive(Debug, Clone, Default)]
pub struct ChannelPolicy {
    pub allowlist: HashSet<(ChannelKind, String)>,
    pub paired_peers: HashSet<(ChannelKind, String)>,
    pending_pairings: HashMap<String, (ChannelKind, String, i64)>,
    pub require_mention_in_groups: bool,
}

impl ChannelPolicy {
    pub fn new(require_mention_in_groups: bool) -> Self {
        Self {
            require_mention_in_groups,
            ..Default::default()
        }
    }

    pub fn allow_peer(&mut self, channel: ChannelKind, peer_id: impl Into<String>) {
        self.allowlist.insert((channel, peer_id.into()));
    }

    /// Issues a short-lived pairing code for `peer_id` on `channel`.
    pub fn issue_pairing_code(
        &mut self,
        channel: ChannelKind,
        peer_id: impl Into<String>,
        ttl_secs: i64,
    ) -> String {
        let peer = peer_id.into();
        let expires_at = Utc::now().timestamp() + ttl_secs.max(1);
        let code = format!(
            "PAIR-{}-{}",
            channel.as_str().to_ascii_uppercase(),
            expires_at % 100_000
        );
        self.pending_pairings
            .insert(code.clone(), (channel, peer, expires_at));
        code
    }

    /// Approves a pending pairing code if unexpired and adds the peer to `paired_peers`.
    pub fn approve_pairing(
        &mut self,
        code: &str,
    ) -> std::result::Result<(ChannelKind, String), ChannelError> {
        let (channel, peer, expires_at) = self
            .pending_pairings
            .remove(code)
            .ok_or(ChannelError::InvalidPairingCode)?;
        if Utc::now().timestamp() > expires_at {
            return Err(ChannelError::InvalidPairingCode);
        }
        self.paired_peers.insert((channel.clone(), peer.clone()));
        Ok((channel, peer))
    }

    /// Validates inbound message authorization and returns an isolated session key.
    pub fn authorize_inbound(
        &self,
        msg: &InboundMessage,
    ) -> std::result::Result<AuthorizedInbound, ChannelError> {
        let key = (msg.channel.clone(), msg.peer_id.clone());
        if !self.allowlist.contains(&key) && !self.paired_peers.contains(&key) {
            return Err(ChannelError::UnauthorizedPeer {
                channel: msg.channel.as_str().to_string(),
                peer_id: msg.peer_id.clone(),
            });
        }
        if msg.is_group && self.require_mention_in_groups && !msg.mentioned_bot {
            return Err(ChannelError::GroupMentionRequired);
        }
        Ok(AuthorizedInbound {
            session_key: format!(
                "{}:{}:{}",
                msg.channel.as_str(),
                msg.account_id,
                msg.peer_id
            ),
            untrusted_source: format!("channel:{}:{}", msg.channel.as_str(), msg.peer_id),
            text: msg.text.clone(),
        })
    }
}

/// Channel adapter SDK trait (`FR-064`, `FR-065`).
pub trait ChannelAdapter {
    fn kind(&self) -> ChannelKind;
    fn parse_inbound(
        &self,
        raw_payload: &Value,
    ) -> std::result::Result<InboundMessage, ChannelError>;
    fn format_outbound(&self, msg: &OutboundMessage) -> std::result::Result<Value, ChannelError>;
}

/// Telegram Bot API adapter (`FR-064`).
pub struct TelegramAdapter {
    pub bot_username: String,
}

impl ChannelAdapter for TelegramAdapter {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Telegram
    }

    fn parse_inbound(&self, raw: &Value) -> std::result::Result<InboundMessage, ChannelError> {
        let msg = raw
            .get("message")
            .ok_or_else(|| ChannelError::MalformedPayload("missing message".into()))?;
        let chat_id = msg["chat"]["id"]
            .as_i64()
            .map(|id| id.to_string())
            .ok_or_else(|| ChannelError::MalformedPayload("missing message.chat.id".into()))?;
        let chat_type = msg["chat"]["type"].as_str().unwrap_or("private");
        let text = msg["text"]
            .as_str()
            .ok_or_else(|| ChannelError::MalformedPayload("missing message.text".into()))?;
        let is_group = chat_type == "group" || chat_type == "supergroup";
        let mentioned_bot = text.contains(&format!("@{}", self.bot_username));
        Ok(InboundMessage {
            channel: ChannelKind::Telegram,
            account_id: self.bot_username.clone(),
            peer_id: chat_id,
            is_group,
            mentioned_bot,
            text: text.to_string(),
            untrusted: true,
        })
    }

    fn format_outbound(&self, msg: &OutboundMessage) -> std::result::Result<Value, ChannelError> {
        let mut payload = json!({ "chat_id": msg.peer_id, "text": msg.text });
        if let Some(ref reply) = msg.reply_to {
            payload["reply_to_message_id"] = json!(reply);
        }
        Ok(payload)
    }
}

impl TelegramAdapter {
    /// Calls Telegram Bot API `getMe` to verify token connectivity (`FR-064`).
    pub async fn get_me(&self, bot_token: &str) -> anyhow::Result<Value> {
        let client = reqwest::Client::new();
        let resp: Value = client
            .get(format!("https://api.telegram.org/bot{bot_token}/getMe"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if resp["ok"].as_bool() != Some(true) {
            anyhow::bail!("Telegram getMe failed: {resp}");
        }
        Ok(resp["result"].clone())
    }

    /// Sends an outbound message via Telegram Bot API `sendMessage` (`FR-064`).
    pub async fn send_message(
        &self,
        bot_token: &str,
        msg: &OutboundMessage,
    ) -> anyhow::Result<Value> {
        let payload = self
            .format_outbound(msg)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let client = reqwest::Client::new();
        let resp: Value = client
            .post(format!(
                "https://api.telegram.org/bot{bot_token}/sendMessage"
            ))
            .json(&payload)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if resp["ok"].as_bool() != Some(true) {
            anyhow::bail!("Telegram sendMessage failed: {resp}");
        }
        Ok(resp["result"].clone())
    }
}

/// Discord Gateway / REST adapter (`FR-064`).
pub struct DiscordAdapter {
    pub bot_user_id: String,
}

impl ChannelAdapter for DiscordAdapter {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Discord
    }

    fn parse_inbound(&self, raw: &Value) -> std::result::Result<InboundMessage, ChannelError> {
        let channel_id = raw["channel_id"]
            .as_str()
            .ok_or_else(|| ChannelError::MalformedPayload("missing channel_id".into()))?;
        let content = raw["content"]
            .as_str()
            .ok_or_else(|| ChannelError::MalformedPayload("missing content".into()))?;
        let is_group = raw.get("guild_id").and_then(Value::as_str).is_some();
        let mentioned_bot = raw["mentions"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .any(|m| m["id"].as_str() == Some(self.bot_user_id.as_str()))
            })
            .unwrap_or(false)
            || content.contains(&format!("<@{}>", self.bot_user_id));
        Ok(InboundMessage {
            channel: ChannelKind::Discord,
            account_id: self.bot_user_id.clone(),
            peer_id: channel_id.to_string(),
            is_group,
            mentioned_bot,
            text: content.to_string(),
            untrusted: true,
        })
    }

    fn format_outbound(&self, msg: &OutboundMessage) -> std::result::Result<Value, ChannelError> {
        let mut payload = json!({ "content": msg.text });
        if let Some(ref reply) = msg.reply_to {
            payload["message_reference"] = json!({ "message_id": reply });
        }
        Ok(payload)
    }
}

impl DiscordAdapter {
    /// Calls Discord REST API `/users/@me` to verify bot token connectivity (`FR-064`).
    pub async fn get_me(&self, bot_token: &str) -> anyhow::Result<Value> {
        let client = reqwest::Client::new();
        let resp: Value = client
            .get("https://discord.com/api/v10/users/@me")
            .header("Authorization", format!("Bot {bot_token}"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if resp["id"].as_str().is_none() {
            anyhow::bail!("Discord /users/@me missing id: {resp}");
        }
        Ok(resp)
    }

    /// Sends an outbound message via Discord REST API `/channels/{id}/messages` (`FR-064`).
    pub async fn send_message(
        &self,
        bot_token: &str,
        msg: &OutboundMessage,
    ) -> anyhow::Result<Value> {
        let payload = self
            .format_outbound(msg)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let client = reqwest::Client::new();
        let resp: Value = client
            .post(format!(
                "https://discord.com/api/v10/channels/{}/messages",
                msg.peer_id
            ))
            .header("Authorization", format!("Bot {bot_token}"))
            .json(&payload)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if resp["id"].as_str().is_none() {
            anyhow::bail!("Discord send_message failed: {resp}");
        }
        Ok(resp)
    }
}

/// Slack Events API / Web API adapter (`FR-064`).
pub struct SlackAdapter {
    pub bot_user_id: String,
}

impl ChannelAdapter for SlackAdapter {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Slack
    }

    fn parse_inbound(&self, raw: &Value) -> std::result::Result<InboundMessage, ChannelError> {
        let ev = raw
            .get("event")
            .ok_or_else(|| ChannelError::MalformedPayload("missing event".into()))?;
        let channel_id = ev["channel"]
            .as_str()
            .ok_or_else(|| ChannelError::MalformedPayload("missing event.channel".into()))?;
        let text = ev["text"]
            .as_str()
            .ok_or_else(|| ChannelError::MalformedPayload("missing event.text".into()))?;
        let channel_type = ev["channel_type"].as_str().unwrap_or("channel");
        let is_group = channel_type != "im";
        let mentioned_bot = text.contains(&format!("<@{}>", self.bot_user_id));
        Ok(InboundMessage {
            channel: ChannelKind::Slack,
            account_id: self.bot_user_id.clone(),
            peer_id: channel_id.to_string(),
            is_group,
            mentioned_bot,
            text: text.to_string(),
            untrusted: true,
        })
    }

    fn format_outbound(&self, msg: &OutboundMessage) -> std::result::Result<Value, ChannelError> {
        let mut payload = json!({ "channel": msg.peer_id, "text": msg.text });
        if let Some(ref ts) = msg.reply_to {
            payload["thread_ts"] = json!(ts);
        }
        Ok(payload)
    }
}

impl SlackAdapter {
    /// Calls Slack Web API `auth.test` to verify bot token connectivity (`FR-064`).
    pub async fn auth_test(&self, bot_token: &str) -> anyhow::Result<Value> {
        let client = reqwest::Client::new();
        let resp: Value = client
            .post("https://slack.com/api/auth.test")
            .header("Authorization", format!("Bearer {bot_token}"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if resp["ok"].as_bool() != Some(true) {
            anyhow::bail!("Slack auth.test failed: {resp}");
        }
        Ok(resp)
    }

    /// Sends an outbound message via Slack Web API `chat.postMessage` (`FR-064`).
    pub async fn send_message(
        &self,
        bot_token: &str,
        msg: &OutboundMessage,
    ) -> anyhow::Result<Value> {
        let payload = self
            .format_outbound(msg)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let client = reqwest::Client::new();
        let resp: Value = client
            .post("https://slack.com/api/chat.postMessage")
            .header("Authorization", format!("Bearer {bot_token}"))
            .json(&payload)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if resp["ok"].as_bool() != Some(true) {
            anyhow::bail!("Slack chat.postMessage failed: {resp}");
        }
        Ok(resp)
    }
}

/// WhatsApp Cloud API adapter (`FR-064`).
pub struct WhatsAppAdapter {
    pub phone_number_id: String,
}

impl ChannelAdapter for WhatsAppAdapter {
    fn kind(&self) -> ChannelKind {
        ChannelKind::WhatsApp
    }

    fn parse_inbound(&self, raw: &Value) -> std::result::Result<InboundMessage, ChannelError> {
        let msg = raw["entry"][0]["changes"][0]["value"]["messages"][0]
            .as_object()
            .ok_or_else(|| ChannelError::MalformedPayload("missing WhatsApp messages[0]".into()))?;
        let from = msg
            .get("from")
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::MalformedPayload("missing from".into()))?;
        let text = msg
            .get("text")
            .and_then(|t| t.get("body"))
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::MalformedPayload("missing text.body".into()))?;
        Ok(InboundMessage {
            channel: ChannelKind::WhatsApp,
            account_id: self.phone_number_id.clone(),
            peer_id: from.to_string(),
            is_group: false,
            mentioned_bot: false,
            text: text.to_string(),
            untrusted: true,
        })
    }

    fn format_outbound(&self, msg: &OutboundMessage) -> std::result::Result<Value, ChannelError> {
        Ok(json!({
            "messaging_product": "whatsapp",
            "to": msg.peer_id,
            "type": "text",
            "text": { "body": msg.text }
        }))
    }
}
