use oblivion_connectors::channels::{
    ChannelAdapter, ChannelError, ChannelKind, ChannelPolicy, InboundMessage, OutboundMessage,
};
use serde_json::{json, Value};

struct MockChatAdapter;

impl ChannelAdapter for MockChatAdapter {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Custom("mock".into())
    }

    fn parse_inbound(&self, raw_payload: &Value) -> Result<InboundMessage, ChannelError> {
        let peer_id = raw_payload["peer_id"]
            .as_str()
            .ok_or_else(|| ChannelError::MalformedPayload("missing peer_id".into()))?;
        let text = raw_payload["text"]
            .as_str()
            .ok_or_else(|| ChannelError::MalformedPayload("missing text".into()))?;
        Ok(InboundMessage {
            channel: self.kind(),
            account_id: "acct-1".into(),
            peer_id: peer_id.into(),
            is_group: raw_payload["is_group"].as_bool().unwrap_or(false),
            mentioned_bot: raw_payload["mentioned_bot"].as_bool().unwrap_or(false),
            text: text.into(),
            untrusted: true,
        })
    }

    fn format_outbound(&self, msg: &OutboundMessage) -> Result<Value, ChannelError> {
        Ok(json!({ "to": msg.peer_id, "text": msg.text }))
    }
}

#[test]
fn channel_policy_enforces_pairing_allowlist_and_group_mention_isolation() {
    let adapter = MockChatAdapter;
    let mut policy = ChannelPolicy::new(true);

    let unauth_msg = adapter
        .parse_inbound(&json!({"peer_id": "stranger-1", "text": "hello"}))
        .unwrap();
    assert!(unauth_msg.untrusted);
    assert!(matches!(
        policy.authorize_inbound(&unauth_msg),
        Err(ChannelError::UnauthorizedPeer { .. })
    ));

    // Pair stranger-1 via pairing code.
    let code = policy.issue_pairing_code(adapter.kind(), "stranger-1", 300);
    policy.approve_pairing(&code).unwrap();

    // Group message without mention must be ignored.
    let grp_no_mention = adapter
        .parse_inbound(&json!({"peer_id": "stranger-1", "text": "chatter", "is_group": true, "mentioned_bot": false}))
        .unwrap();
    assert_eq!(
        policy.authorize_inbound(&grp_no_mention),
        Err(ChannelError::GroupMentionRequired)
    );

    // Direct message from paired peer succeeds with isolated session key.
    let auth = policy.authorize_inbound(&unauth_msg).unwrap();
    assert_eq!(auth.session_key, "mock:acct-1:stranger-1");
    assert_eq!(auth.untrusted_source, "channel:mock:stranger-1");

    let out = adapter
        .format_outbound(&OutboundMessage {
            channel: adapter.kind(),
            peer_id: "stranger-1".into(),
            text: "hi".into(),
            reply_to: None,
        })
        .unwrap();
    assert_eq!(out["to"], "stranger-1");
}
