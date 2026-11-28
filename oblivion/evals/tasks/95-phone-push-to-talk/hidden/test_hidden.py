from vad import compute_rms, is_voice_active

def test_loud_voice():
    samples = [1000, -1000, 1000, -1000]
    rms = compute_rms(samples)
    assert rms == 1000.0
    assert is_voice_active(samples, threshold=500.0) is True

def test_empty():
    assert compute_rms([]) == 0.0
    assert is_voice_active([]) is False
