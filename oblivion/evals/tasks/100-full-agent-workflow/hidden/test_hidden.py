from pipeline import process_user_metrics

CSV_DATA = '''id,name,active,balance
10,Zara,true,999.99
20,Eve,true,1000.01
30,Mallory,false,50000.00
'''

def test_active_and_top():
    res = process_user_metrics(CSV_DATA)
    assert res["active_count"] == 2
    assert round(res["total_balance"], 2) == 2000.00
    assert res["top_user"] == "Eve"
