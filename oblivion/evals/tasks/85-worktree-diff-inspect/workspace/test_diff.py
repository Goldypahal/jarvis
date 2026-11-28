from diff_inspector import parse_diff_stats

SAMPLE_DIFF = '''--- a/main.py
+++ b/main.py
@@ -1,3 +1,4 @@
 def hello():
+    print("world")
     return True
-    print("old")
'''

def test_stats():
    stats = parse_diff_stats(SAMPLE_DIFF)
    assert stats["files_changed"] == 1
    assert stats["insertions"] == 1
    assert stats["deletions"] == 1
