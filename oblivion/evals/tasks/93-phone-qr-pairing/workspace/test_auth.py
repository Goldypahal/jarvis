from phone_auth import create_pairing_challenge, verify_pairing_challenge

def test_pairing_cycle():
    now = 1000
    sess = create_pairing_challenge("phone-1", "secret", ttl_seconds=300)
    assert "code" in sess
    assert verify_pairing_challenge(sess["code"], sess, now + 10) is True
