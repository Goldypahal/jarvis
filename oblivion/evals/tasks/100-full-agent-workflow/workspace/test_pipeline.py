from pipeline import process_user_metrics

SAMPLE_CSV = '''id,name,active,balance
1,Alice,true,100.50
2,Bob,false,500.00
3,Charlie,true,250.25
'''

def test_metrics():
    res = process_user_metrics(SAMPLE_CSV)
    assert res["active_count"] == 2
    assert res["total_balance"] == 350.75
    assert res["top_user"] == "Charlie"
