from truncator import truncate_middle

def test_proportional_slices():
    text = "HEAD_" + ("x" * 100) + "_TAIL"
    res = truncate_middle(text, 30, marker="[...]")
    assert len(res) <= 30
    assert res.startswith("HEAD_")
    assert res.endswith("_TAIL")
