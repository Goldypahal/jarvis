from reporter import compute_weekly_summary

def test_empty_and_single():
    assert compute_weekly_summary([]) == {"total_runs": 0, "overall_pass_rate": 0.0, "best_model": None, "models": {}}
    runs = [{"model": "gemini", "passed": 10, "total": 10}]
    res = compute_weekly_summary(runs)
    assert res["overall_pass_rate"] == 100.0
    assert res["best_model"] == "gemini"
