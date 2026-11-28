from phone_auth import create_pairing_challenge, verify_pairing_challenge

def test_expiry_and_bad_code():
    now = 1000000
    sess = create_pairing_challenge("phone-2", "secret-key", ttl_seconds=60)
    # Expired
    assert verify_pairing_challenge(sess["code"], sess, now + 61) is False
    # Bad code
    assert verify_pairing_challenge("000000", sess, now + 10) is False
