import datetime
from scheduler import parse_cron_next

def test_hourly():
    base = 1700000000 # 2023-11-14 22:13:20 UTC
    next_run = parse_cron_next("0 * * * *", base)
    dt = datetime.datetime.fromtimestamp(next_run, tz=datetime.timezone.utc)
    assert dt.minute == 0
    assert next_run > base
