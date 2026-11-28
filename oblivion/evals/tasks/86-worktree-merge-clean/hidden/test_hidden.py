from merge_check import can_clean_merge

def test_conflict():
    base = {"common.py": "000"}
    a = {"common.py": "111"}
    b = {"common.py": "222"}
    assert can_clean_merge(base, a, b) is False

def test_identical_change():
    base = {"same.py": "000"}
    a = {"same.py": "xxx"}
    b = {"same.py": "xxx"}
    assert can_clean_merge(base, a, b) is True
