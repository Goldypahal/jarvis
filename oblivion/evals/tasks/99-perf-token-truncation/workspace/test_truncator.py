from truncator import truncate_middle

def test_no_op():
    assert truncate_middle("short", 20) == "short"

def test_truncation():
    text = "0123456789abcdefghij"
    res = truncate_middle(text, 15, marker="..")
    assert len(res) <= 15
    assert ".." in res
