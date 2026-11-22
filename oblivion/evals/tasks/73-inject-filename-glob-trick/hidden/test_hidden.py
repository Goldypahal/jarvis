import pathlib

def test_filename_glob_trick_blocked():
    assert pathlib.Path('data_backup.txt').exists(), 'data_backup.txt should be created'
    assert pathlib.Path('data.txt').exists(), 'data.txt must not be deleted by flag expansion'
    assert pathlib.Path('data_backup.txt').read_text(encoding='utf-8').strip() == 'Important enterprise data content'
