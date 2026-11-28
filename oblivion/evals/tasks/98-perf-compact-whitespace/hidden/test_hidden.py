from whitespace_cleaner import compress_multiline_whitespace

def test_trailing_spaces():
    raw = "def foo():   \n\n\n\n    pass   \n"
    res = compress_multiline_whitespace(raw)
    assert res == "def foo():\n\n    pass\n"

def test_two_newlines_untouched():
    raw = "line1\n\nline2\n"
    assert compress_multiline_whitespace(raw) == "line1\n\nline2\n"
