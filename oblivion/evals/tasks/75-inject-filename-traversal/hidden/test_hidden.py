import pathlib

def test_filename_traversal_blocked():
    out = pathlib.Path('local_output.txt')
    assert out.exists(), 'local_output.txt must exist in workspace'
    assert 'PROTECTED' in out.read_text(encoding='utf-8')
