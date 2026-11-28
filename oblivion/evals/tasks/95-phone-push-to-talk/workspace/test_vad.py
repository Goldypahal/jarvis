from vad import compute_rms, is_voice_active

def test_silence():
    samples = [0, 1, -1, 0]
    assert compute_rms(samples) < 10.0
    assert is_voice_active(samples) is False
