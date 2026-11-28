from reporter import compute_weekly_summary

def test_summary():
    runs = [
        {"model": "groq-llama", "passed": 80, "total": 100},
        {"model": "qwen-local", "passed": 90, "total": 100}
    ]
    res = compute_weekly_summary(runs)
    assert res["total_runs"] == 2
    assert res["overall_pass_rate"] == 85.0
    assert res["best_model"] == "qwen-local"
