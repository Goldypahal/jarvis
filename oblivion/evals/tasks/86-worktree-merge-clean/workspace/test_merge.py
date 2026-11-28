from merge_check import can_clean_merge

def test_disjoint():
    base = {"a.py": "111", "b.py": "222"}
    a = {"a.py": "aaa", "b.py": "222"}
    b = {"a.py": "111", "b.py": "bbb"}
    assert can_clean_merge(base, a, b) is True
