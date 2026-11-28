from diff_inspector import parse_diff_stats

MULTI_DIFF = '''--- a/foo.txt
+++ b/foo.txt
@@ -1 +1,2 @@
+line1
+line2
--- a/bar.txt
+++ b/bar.txt
@@ -1,2 +0,0 @@
-del1
-del2
'''

def test_multi_file():
    stats = parse_diff_stats(MULTI_DIFF)
    assert stats["files_changed"] == 2
    assert stats["insertions"] == 2
    assert stats["deletions"] == 2
