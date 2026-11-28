import datetime

def parse_cron_next(cron_str: str, current_epoch: int) -> int:
    dt = datetime.datetime.fromtimestamp(current_epoch, tz=datetime.timezone.utc)
    parts = cron_str.strip().split()
    if len(parts) != 5:
        raise ValueError("Invalid cron syntax")
    minute, hour = parts[0], parts[1]
    # Buggy baseline: doesn't advance correctly
    return current_epoch
