use oblivion_connectors::channels::{
    ChannelAdapter, ChannelKind, ChannelPolicy, DiscordAdapter, OutboundMessage, SlackAdapter,
    TelegramAdapter, WhatsAppAdapter,
};
use serde_json::json;

#[test]
fn telegram_and_discord_adapters_parse_inbound_and_format_outbound() {
    let tg = TelegramAdapter {
        bot_username: "jarvis_bot".into(),
    };
    let tg_in = tg
        .parse_inbound(&json!({
            "message": {
                "chat": { "id": 987654, "type": "group" },
                "text": "@jarvis_bot status"
            }
        }))
        .unwrap();
    assert_eq!(tg_in.channel, ChannelKind::Telegram);
    assert!(tg_in.is_group && tg_in.mentioned_bot && tg_in.untrusted);
    let tg_out = tg
        .format_outbound(&OutboundMessage {
            channel: ChannelKind::Telegram,
            peer_id: "987654".into(),
            text: "all green".into(),
            reply_to: Some("42".into()),
        })
        .unwrap();
    assert_eq!(tg_out["chat_id"], "987654");
    assert_eq!(tg_out["reply_to_message_id"], "42");

    let dc = DiscordAdapter {
        bot_user_id: "112233".into(),
    };
    let dc_in = dc
        .parse_inbound(&json!({
            "channel_id": "chan-9",
            "guild_id": "guild-1",
            "content": "hey <@112233> check build",
            "mentions": [{ "id": "112233" }]
        }))
        .unwrap();
    assert_eq!(dc_in.channel, ChannelKind::Discord);
    assert!(dc_in.is_group && dc_in.mentioned_bot);

    let mut policy = ChannelPolicy::new(true);
    policy.allow_peer(ChannelKind::Telegram, "987654");
    policy.allow_peer(ChannelKind::Discord, "chan-9");
    assert_eq!(
        policy.authorize_inbound(&tg_in).unwrap().session_key,
        "telegram:jarvis_bot:987654"
    );
    assert_eq!(
        policy.authorize_inbound(&dc_in).unwrap().session_key,
        "discord:112233:chan-9"
    );
}

#[test]
fn slack_and_whatsapp_adapters_parse_inbound_and_format_outbound() {
    let slack = SlackAdapter {
        bot_user_id: "U_BOT".into(),
    };
    let sl_in = slack
        .parse_inbound(&json!({
            "event": {
                "channel": "C123",
                "channel_type": "channel",
                "text": "<@U_BOT> summarize"
            }
        }))
        .unwrap();
    assert_eq!(sl_in.channel, ChannelKind::Slack);
    assert!(sl_in.is_group && sl_in.mentioned_bot);
    let sl_out = slack
        .format_outbound(&OutboundMessage {
            channel: ChannelKind::Slack,
            peer_id: "C123".into(),
            text: "done".into(),
            reply_to: Some("1700000.1".into()),
        })
        .unwrap();
    assert_eq!(sl_out["thread_ts"], "1700000.1");

    let wa = WhatsAppAdapter {
        phone_number_id: "15550001".into(),
    };
    let wa_in = wa
        .parse_inbound(&json!({
            "entry": [{
                "changes": [{
                    "value": {
                        "messages": [{
                            "from": "15551234567",
                            "text": { "body": "ping" }
                        }]
                    }
                }]
            }]
        }))
        .unwrap();
    assert_eq!(wa_in.channel, ChannelKind::WhatsApp);
    assert_eq!(wa_in.peer_id, "15551234567");
    let wa_out = wa
        .format_outbound(&OutboundMessage {
            channel: ChannelKind::WhatsApp,
            peer_id: "15551234567".into(),
            text: "pong".into(),
            reply_to: None,
        })
        .unwrap();
    assert_eq!(wa_out["messaging_product"], "whatsapp");
    assert_eq!(wa_out["text"]["body"], "pong");
}

#[tokio::test]
async fn telegram_live_bot_api_get_me_when_token_configured() {
    let Ok(token) = std::env::var("TELEGRAM_BOT_TOKEN") else {
        return;
    };
    if token.trim().is_empty() {
        return;
    }
    let tg = TelegramAdapter {
        bot_username: "goldypahal123bot".into(),
    };
    let me = tg.get_me(&token).await.expect("Telegram getMe failed");
    assert!(me["username"].as_str().is_some());

    if let Ok(chat_id) = std::env::var("TELEGRAM_TEST_CHAT_ID") {
        if !chat_id.trim().is_empty() {
            let sent = tg
                .send_message(
                    &token,
                    &OutboundMessage {
                        channel: ChannelKind::Telegram,
                        peer_id: chat_id,
                        text: "Jarvis Telegram live integration smoke test ok".into(),
                        reply_to: None,
                    },
                )
                .await
                .expect("Telegram sendMessage failed");
            assert!(sent["message_id"].as_i64().is_some());
        }
    }
}

#[tokio::test]
async fn discord_live_bot_api_get_me_when_token_configured() {
    let Ok(token) = std::env::var("DISCORD_BOT_TOKEN") else {
        return;
    };
    if token.trim().is_empty() {
        return;
    }
    let dc = DiscordAdapter {
        bot_user_id: String::new(),
    };
    let me = dc.get_me(&token).await.expect("Discord /users/@me failed");
    assert!(me["id"].as_str().is_some());
    assert!(me["username"].as_str().is_some());

    if let Ok(channel_id) = std::env::var("DISCORD_TEST_CHANNEL_ID") {
        if !channel_id.trim().is_empty() {
            let sent = dc
                .send_message(
                    &token,
                    &OutboundMessage {
                        channel: ChannelKind::Discord,
                        peer_id: channel_id,
                        text: "Jarvis Discord live integration smoke test ok".into(),
                        reply_to: None,
                    },
                )
                .await
                .expect("Discord send_message failed");
            assert!(sent["id"].as_str().is_some());
        }
    }
}

#[tokio::test]
async fn slack_live_api_auth_test_when_token_configured() {
    let Ok(token) = std::env::var("SLACK_BOT_TOKEN") else {
        return;
    };
    if token.trim().is_empty() {
        return;
    }
    let slack = SlackAdapter {
        bot_user_id: String::new(),
    };
    let auth = slack
        .auth_test(&token)
        .await
        .expect("Slack auth.test failed");
    assert_eq!(auth["ok"].as_bool(), Some(true));
    assert!(auth["user_id"].as_str().is_some());

    if let Ok(channel_id) = std::env::var("SLACK_TEST_CHANNEL_ID") {
        if !channel_id.trim().is_empty() {
            let sent = slack
                .send_message(
                    &token,
                    &OutboundMessage {
                        channel: ChannelKind::Slack,
                        peer_id: channel_id,
                        text: "Jarvis Slack live integration smoke test ok".into(),
                        reply_to: None,
                    },
                )
                .await
                .expect("Slack chat.postMessage failed");
            assert_eq!(sent["ok"].as_bool(), Some(true));
        }
    }
}
