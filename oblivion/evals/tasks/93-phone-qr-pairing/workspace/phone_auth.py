import hashlib, time, hmac

def create_pairing_challenge(device_id: str, secret_key: str, ttl_seconds: int = 300) -> dict:
    # Stubs
    return {}

def verify_pairing_challenge(code: str, session: dict, current_time: int) -> bool:
    # Stubs
    return False
