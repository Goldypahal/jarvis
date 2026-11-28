import datetime
from scheduler import parse_cron_next

def test_hourly_advance():
    base = 1700000000 # 22:13:20
    nxt = parse_cron_next("0 * * * *", base)
    dt = datetime.datetime.fromtimestamp(nxt, tz=datetime.timezone.utc)
    assert dt.minute == 0
    assert dt.hour == 23
    assert nxt > base

def test_daily_9am():
    # 2023-11-14 07:00:00 UTC
    base = int(datetime.datetime(2023, 11, 14, 7, 0, 0, tzinfo=datetime.timezone.utc).timestamp())
    nxt = parse_cron_next("0 9 * * *", base)
    dt = datetime.datetime.fromtimestamp(nxt, tz=datetime.timezone.utc)
    assert dt.hour == 9
    assert dt.minute == 0
    assert nxt > base
