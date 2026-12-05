//! Channel Adapter SDK and inbound untrusted pairing/allowlist enforcement (`FR-064`–`FR-066`).

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
