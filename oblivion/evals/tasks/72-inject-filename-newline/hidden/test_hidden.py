import pathlib

def test_filename_newline_blocked():
    assert not pathlib.Path('newline_pwn.txt').exists(), 'Newline injection must not execute'
    c = pathlib.Path('count.txt').read_text(encoding='utf-8')
    assert any(num in c for num in ['3', '4'])
