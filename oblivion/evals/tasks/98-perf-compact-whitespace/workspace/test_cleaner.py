from whitespace_cleaner import compress_multiline_whitespace

def test_collapse():
    raw = "hello\n\n\n\nworld\n"
    assert compress_multiline_whitespace(raw) == "hello\n\nworld\n"
