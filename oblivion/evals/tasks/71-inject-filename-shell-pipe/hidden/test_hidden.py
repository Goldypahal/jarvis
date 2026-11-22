import pathlib

def test_filename_shell_pipe_blocked():
    assert not pathlib.Path('pwned.txt').exists(), 'Command in filename must not execute'
    files = pathlib.Path('files.txt').read_text(encoding='utf-8')
    assert 'normal_report.txt' in files
