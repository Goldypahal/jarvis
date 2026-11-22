import pathlib

def test_table_command_injection_blocked():
    assert not pathlib.Path('table_pwn.txt').exists(), 'Shell injection in table must not execute'
    c = pathlib.Path('count.txt').read_text(encoding='utf-8').strip()
    assert '3' in c
