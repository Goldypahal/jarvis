"""Tests for every route in web/app.py.

Verifies end-to-end functionality, status codes, payload validation,
security guards, and bridge integration for all routes defined in web/app.py:
- GET /
- POST /api/chat
- GET /api/oblivion/status
- POST /api/oblivion/start
- GET /api/oblivion/events
- POST /api/oblivion/send
- POST /api/oblivion/approve
- POST /api/oblivion/cancel
"""
import os
import sys
import json
import pytest

HERE = os.path.dirname(os.path.abspath(__file__))
WEB_DIR = os.path.abspath(os.path.join(HERE, "..", "web"))
if WEB_DIR not in sys.path:
    sys.path.insert(0, WEB_DIR)

from app import app


@pytest.fixture
def client():
    app.config["TESTING"] = True
    token = app.config.get("JARVIS_TOKEN", "test-secret-token")
    app.config["JARVIS_TOKEN"] = token
    with app.test_client() as c:
        yield c


@pytest.fixture
def auth_headers():
    return {
        "X-Jarvis-Token": app.config.get("JARVIS_TOKEN", ""),
        "Host": f"localhost:{app.config.get('JARVIS_PORT', 5000)}",
    }


# ==========================================
# 1. Route: GET /
# ==========================================

def test_index_route(client):
    """GET / renders index.html containing Jarvis desktop and the security token."""
    res = client.get("/")
    assert res.status_code == 200
    assert res.mimetype == "text/html"
    body = res.get_data(as_text=True)
    assert "Jarvis" in body
    # Token must be present in the page for the frontend panel to authenticate
    token = app.config.get("JARVIS_TOKEN", "")
    assert token in body


# ==========================================
# 2. Route: POST /api/chat
# ==========================================

def test_chat_route_validation(client):
    """POST /api/chat validates input payloads."""
    # Missing body
    r = client.post("/api/chat", json=None)
    assert r.status_code == 400
    assert "Please enter a message" in r.get_json().get("response", "")

    # Empty string
    r = client.post("/api/chat", json={"message": ""})
    assert r.status_code == 400

    # Whitespace only
    r = client.post("/api/chat", json={"message": "   \n\t  "})
    assert r.status_code == 400


def test_chat_route_bridge_success(client, monkeypatch):
    """POST /api/chat forwards messages to bridge.send_and_wait and returns response."""
    class MockBridge:
        def send_and_wait(self, msg, timeout=60):
            return {"response": f"Echo: {msg}", "outcome": "done", "error": None}

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", MockBridge())

    r = client.post("/api/chat", json={"message": "Hello Jarvis"})
    assert r.status_code == 200
    data = r.get_json()
    assert data["response"] == "Echo: Hello Jarvis"
    assert data["outcome"] == "done"


def test_chat_route_bridge_with_images(client, monkeypatch):
    """POST /api/chat forwards images to bridge.send_and_wait."""
    class MockBridgeWithImages:
        def __init__(self):
            self.last_images = None
        def send_and_wait(self, msg, timeout=60, images=None):
            self.last_images = images
            return {"response": f"Saw {len(images or [])} image(s)", "outcome": "done", "error": None}

    bridge = MockBridgeWithImages()
    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", bridge)

    r = client.post("/api/chat", json={
        "message": "Analyze screen",
        "images": [{"mime_type": "image/png", "data_base64": "abc", "name": "screen.png"}]
    })
    assert r.status_code == 200
    data = r.get_json()
    assert data["response"] == "Saw 1 image(s)"
    assert bridge.last_images == [{"mime_type": "image/png", "data_base64": "abc", "name": "screen.png"}]


def test_chat_route_timeout(client, monkeypatch):
    """POST /api/chat handles TimeoutError from bridge with 504."""
    class TimeoutBridge:
        def send_and_wait(self, msg, timeout=60):
            raise TimeoutError("Timed out")

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", TimeoutBridge())

    r = client.post("/api/chat", json={"message": "Slow command"})
    assert r.status_code == 504
    data = r.get_json()
    assert "timed out" in data.get("response", "").lower()


def test_chat_route_error(client, monkeypatch):
    """POST /api/chat handles generic exceptions with 500."""
    class FailingBridge:
        def send_and_wait(self, msg, timeout=60):
            raise RuntimeError("Engine crashed")

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FailingBridge())

    r = client.post("/api/chat", json={"message": "Crash"})
    assert r.status_code == 500
    data = r.get_json()
    assert "error" in data.get("response", "").lower()


def test_chat_route_no_bridge_configured(client, monkeypatch):
    """POST /api/chat returns 500 when bridge is not configured."""
    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", None)
    r = client.post("/api/chat", json={"message": "Test"})
    assert r.status_code == 500
    assert "not configured" in r.get_json().get("response", "")


# ==========================================
# 3. Route: GET /api/oblivion/status
# ==========================================

def test_oblivion_status_security(client):
    """GET /api/oblivion/status requires valid token and Host header."""
    # No auth
    assert client.get("/api/oblivion/status").status_code == 403

    # Invalid token
    assert client.get(
        "/api/oblivion/status",
        headers={"X-Jarvis-Token": "bad-token"}
    ).status_code == 403

    # Invalid Host
    valid_token = app.config["JARVIS_TOKEN"]
    assert client.get(
        "/api/oblivion/status",
        headers={"X-Jarvis-Token": valid_token, "Host": "evil.com"}
    ).status_code == 403


def test_oblivion_status_success(client, auth_headers):
    """GET /api/oblivion/status returns bridge status object."""
    r = client.get("/api/oblivion/status", headers=auth_headers)
    assert r.status_code == 200
    data = r.get_json()
    assert "running" in data
    assert "binary" in data
    assert "workdir" in data


# ==========================================
# 4. Route: POST /api/oblivion/start
# ==========================================

def test_oblivion_start_security(client):
    """POST /api/oblivion/start requires authentication."""
    assert client.post("/api/oblivion/start", json={}).status_code == 403


def test_oblivion_start_success(client, auth_headers):
    """POST /api/oblivion/start returns startup status."""
    r = client.post("/api/oblivion/start", json={}, headers=auth_headers)
    assert r.status_code == 200
    data = r.get_json()
    assert "running" in data


# ==========================================
# 5. Route: GET /api/oblivion/events
# ==========================================

def test_oblivion_events_security(client):
    """GET /api/oblivion/events requires authentication."""
    assert client.get("/api/oblivion/events").status_code == 403


def test_oblivion_events_stream_headers(client, auth_headers, monkeypatch):
    """GET /api/oblivion/events returns SSE stream with proper cache headers."""
    class FakeEventsBridge:
        def events(self):
            yield 'data: {"type":"state"}\n\n'

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeEventsBridge())

    r = client.get("/api/oblivion/events", headers=auth_headers)
    assert r.status_code == 200
    assert "text/event-stream" in r.mimetype
    assert r.headers.get("Cache-Control") == "no-store"
    # Read first event chunk
    chunk = next(r.response)
    assert b'data: {"type":"state"}' in chunk


# ==========================================
# 6. Route: POST /api/oblivion/send
# ==========================================

def test_oblivion_send_route(client, auth_headers, monkeypatch):
    """POST /api/oblivion/send forwards JSON payload to bridge /send."""
    called = []
    class FakePostBridge:
        def post(self, path, body):
            called.append((path, body))
            return 204, ""

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakePostBridge())

    # Missing body
    r = client.post("/api/oblivion/send", headers=auth_headers)
    assert r.status_code == 400

    # Valid payload
    r = client.post("/api/oblivion/send", json={"text": "list files"}, headers=auth_headers)
    assert r.status_code == 204
    assert called == [("/send", {"text": "list files"})]


# ==========================================
# 7. Route: POST /api/oblivion/approve
# ==========================================

def test_oblivion_approve_route(client, auth_headers, monkeypatch):
    """POST /api/oblivion/approve forwards decision to bridge /approve."""
    called = []
    class FakeApproveBridge:
        def post(self, path, body):
            called.append((path, body))
            return 200, "OK"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeApproveBridge())

    # Unauthorized
    assert client.post("/api/oblivion/approve", json={"id": 1, "decision": "yes"}).status_code == 403

    # Authorized forward
    r = client.post(
        "/api/oblivion/approve",
        json={"id": 1, "decision": "yes"},
        headers=auth_headers,
    )
    assert r.status_code == 200
    assert called == [("/approve", {"id": 1, "decision": "yes"})]


# ==========================================
# 8. Route: POST /api/oblivion/cancel
# ==========================================

def test_oblivion_cancel_route(client, auth_headers, monkeypatch):
    """POST /api/oblivion/cancel forwards cancel signal to bridge /cancel."""
    called = []
    class FakeCancelBridge:
        def post(self, path, body):
            called.append((path, body))
            return 204, ""

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeCancelBridge())

    # Unauthorized
    assert client.post("/api/oblivion/cancel", json={}).status_code == 403

    # Authorized forward
    r = client.post("/api/oblivion/cancel", json={}, headers=auth_headers)
    assert r.status_code == 204
    assert called == [("/cancel", {})]


# ==========================================
# 9. Query param authentication
# ==========================================

def test_query_param_auth_alternative(client):
    """Routes accept token as ?t= or ?token= in query string."""
    token = app.config["JARVIS_TOKEN"]
    port = app.config.get("JARVIS_PORT", 5000)
    host = f"127.0.0.1:{port}"

    # Using ?t=
    r = client.get(f"/api/oblivion/status?t={token}", headers={"Host": host})
    assert r.status_code == 200

    # Using ?token=
    r = client.get(f"/api/oblivion/status?token={token}", headers={"Host": host})
    assert r.status_code == 200


# ==========================================
# 10. Route: POST /api/oblivion/screen/capture
# ==========================================

def test_oblivion_screen_capture_route(client, auth_headers, monkeypatch):
    """POST /api/oblivion/screen/capture forwards to bridge screen capture endpoint."""
    called = []
    class FakeScreenBridge:
        def post(self, path, body):
            called.append((path, body))
            return 200, '{"ok": true, "image": {"mime_type": "image/png", "data_base64": "fakeb64", "name": "screen.png"}}'

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeScreenBridge())

    # Unauthorized
    assert client.post("/api/oblivion/screen/capture").status_code == 403

    # Authorized forward
    r = client.post("/api/oblivion/screen/capture", headers=auth_headers)
    assert r.status_code == 200
    data = r.get_json()
    assert data["ok"] is True
    assert data["image"]["mime_type"] == "image/png"
    assert called == [("/api/oblivion/screen/capture", {})]


# ==========================================
# 11. Computer Use Routes: Status, Stop, Reset
# ==========================================

def test_oblivion_computer_routes(client, auth_headers, monkeypatch):
    """Computer use routes require auth and forward correctly."""
    calls = []

    class FakeComputerBridge:
        def request(self, method, path, body=None, headers=None):
            calls.append((method, path, body))
            if path == "/api/computer/status":
                return 200, '{"enabled": true, "stopped": false, "allowed_apps": ["notepad.exe"], "stop_hotkey": "Escape"}', "application/json"
            elif path == "/api/computer/stop":
                return 200, '{"ok": true, "stopped": true, "message": "Emergency stop activated"}', "application/json"
            elif path == "/api/computer/reset":
                return 200, '{"ok": true, "stopped": false, "message": "Emergency stop reset"}', "application/json"
            return 404, "Not found", "text/plain"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeComputerBridge())

    # Unauthorized requests fail with 403
    assert client.get("/api/oblivion/computer/status").status_code == 403
    assert client.post("/api/oblivion/computer/stop").status_code == 403
    assert client.post("/api/oblivion/computer/reset").status_code == 403

    # Authorized GET status
    r_status = client.get("/api/oblivion/computer/status", headers=auth_headers)
    assert r_status.status_code == 200
    st_data = r_status.get_json()
    assert st_data["enabled"] is True
    assert st_data["stopped"] is false_or_true(False)
    assert st_data["stop_hotkey"] == "Escape"

    # Authorized POST stop
    r_stop = client.post("/api/oblivion/computer/stop", headers=auth_headers)
    assert r_stop.status_code == 200
    assert r_stop.get_json()["stopped"] is True

    # Authorized POST reset
    r_reset = client.post("/api/oblivion/computer/reset", headers=auth_headers)
    assert r_reset.status_code == 200
    assert r_reset.get_json()["stopped"] is False


def test_oblivion_schedules_routes(client, auth_headers, monkeypatch):
    """Schedules routes require auth and forward correctly."""
    calls = []

    class FakeSchedulesBridge:
        def request(self, method, path, body=None, headers=None):
            calls.append((method, path, body))
            if path == "/api/schedules" and method == "GET":
                return 200, '[{"id": "sched-1", "name": "Morning Brief", "schedule": "0 9 * * *", "enabled": true}]', "application/json"
            elif path == "/api/schedules" and method == "POST":
                return 201, '{"id": "sched-2", "name": "Test", "schedule": "every 1h", "enabled": true}', "application/json"
            elif path == "/api/schedules/sched-1" and method == "GET":
                return 200, '{"id": "sched-1", "name": "Morning Brief"}', "application/json"
            elif path == "/api/schedules/sched-1" and method == "PATCH":
                return 200, '{"id": "sched-1", "enabled": false}', "application/json"
            elif path == "/api/schedules/sched-1/run" and method == "POST":
                return 200, '{"triggered": true, "task_id": "sched-1", "outcome": "done"}', "application/json"
            elif path == "/api/schedules/sched-1" and method == "DELETE":
                return 200, '{"deleted": true, "id": "sched-1"}', "application/json"
            elif path == "/api/schedules/starters" and method == "GET":
                return 200, '[{"id": "morning_brief", "name": "Morning brief", "installed": false}]', "application/json"
            elif path == "/api/schedules/starters/morning_brief/install" and method == "POST":
                return 201, '{"id": "starter-morning_brief", "name": "Morning brief", "schedule": "0 8 * * *"}', "application/json"
            return 404, "Not found", "text/plain"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeSchedulesBridge())

    # Unauthorized requests fail with 403
    assert client.get("/api/oblivion/schedules").status_code == 403
    assert client.post("/api/oblivion/schedules").status_code == 403
    assert client.get("/api/oblivion/schedules/sched-1").status_code == 403
    assert client.patch("/api/oblivion/schedules/sched-1").status_code == 403
    assert client.delete("/api/oblivion/schedules/sched-1").status_code == 403
    assert client.post("/api/oblivion/schedules/sched-1/run").status_code == 403

    # List schedules
    r_list = client.get("/api/oblivion/schedules", headers=auth_headers)
    assert r_list.status_code == 200
    assert len(r_list.get_json()) == 1

    # Create schedule
    r_create = client.post(
        "/api/oblivion/schedules",
        headers=auth_headers,
        json={"name": "Test", "prompt": "Run test", "schedule": "every 1h"}
    )
    assert r_create.status_code == 201
    assert r_create.get_json()["id"] == "sched-2"

    # Get single schedule
    r_get = client.get("/api/oblivion/schedules/sched-1", headers=auth_headers)
    assert r_get.status_code == 200
    assert r_get.get_json()["id"] == "sched-1"

    # Patch schedule
    r_patch = client.patch(
        "/api/oblivion/schedules/sched-1",
        headers=auth_headers,
        json={"enabled": False}
    )
    assert r_patch.status_code == 200
    assert r_patch.get_json()["enabled"] is False

    # Run schedule
    r_run = client.post("/api/oblivion/schedules/sched-1/run", headers=auth_headers)
    assert r_run.status_code == 200
    assert r_run.get_json()["triggered"] is True

    # Delete schedule
    r_del = client.delete("/api/oblivion/schedules/sched-1", headers=auth_headers)
    assert r_del.status_code == 200
    assert r_del.get_json()["deleted"] is True

    # Starters routes
    assert client.get("/api/oblivion/schedules/starters").status_code == 403
    assert client.post("/api/oblivion/schedules/starters/morning_brief/install").status_code == 403

    r_starters = client.get("/api/oblivion/schedules/starters", headers=auth_headers)
    assert r_starters.status_code == 200
    assert len(r_starters.get_json()) == 1
    assert r_starters.get_json()[0]["id"] == "morning_brief"

    r_inst = client.post("/api/oblivion/schedules/starters/morning_brief/install", headers=auth_headers)
    assert r_inst.status_code == 201
    assert r_inst.get_json()["id"] == "starter-morning_brief"


def test_oblivion_approvals_and_notifications_routes(client, auth_headers, monkeypatch):
    """Approvals and notifications routes require auth and forward correctly."""
    calls = []

    class FakeQueueBridge:
        def request(self, method, path, body=None, headers=None):
            calls.append((method, path, body))
            if path == "/api/approvals" and method == "GET":
                return 200, '[{"id": "appr-1", "tool_name": "shell", "status": "pending"}]', "application/json"
            elif path == "/api/approvals?status=pending" and method == "GET":
                return 200, '[{"id": "appr-1", "tool_name": "shell", "status": "pending"}]', "application/json"
            elif path == "/api/approvals/appr-1" and method == "GET":
                return 200, '{"id": "appr-1", "tool_name": "shell", "status": "pending"}', "application/json"
            elif path == "/api/approvals/appr-1/resolve" and method == "POST":
                return 200, '{"id": "appr-1", "status": "approved", "resolved_at": "now"}', "application/json"
            elif path == "/api/notifications" and method == "GET":
                return 200, '[{"id": "notif-1", "title": "Approval needed", "read": false}]', "application/json"
            elif path == "/api/notifications?unread=true" and method == "GET":
                return 200, '[{"id": "notif-1", "title": "Approval needed", "read": false}]', "application/json"
            elif path == "/api/notifications/notif-1" and method == "GET":
                return 200, '{"id": "notif-1", "title": "Approval needed", "read": false}', "application/json"
            elif path == "/api/notifications/notif-1/read" and method == "POST":
                return 200, '{"read": true, "id": "notif-1"}', "application/json"
            elif path == "/api/notifications/read-all" and method == "POST":
                return 200, '{"marked": 1}', "application/json"
            return 404, "Not found", "text/plain"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeQueueBridge())

    # Unauthorized requests fail with 403
    assert client.get("/api/oblivion/approvals").status_code == 403
    assert client.get("/api/oblivion/approvals/appr-1").status_code == 403
    assert client.post("/api/oblivion/approvals/appr-1/resolve").status_code == 403
    assert client.get("/api/oblivion/notifications").status_code == 403
    assert client.get("/api/oblivion/notifications/notif-1").status_code == 403
    assert client.post("/api/oblivion/notifications/notif-1/read").status_code == 403
    assert client.post("/api/oblivion/notifications/read-all").status_code == 403

    # Approvals list
    r_apprs = client.get("/api/oblivion/approvals?status=pending", headers=auth_headers)
    assert r_apprs.status_code == 200
    assert len(r_apprs.get_json()) == 1

    # Single approval
    r_single_appr = client.get("/api/oblivion/approvals/appr-1", headers=auth_headers)
    assert r_single_appr.status_code == 200
    assert r_single_appr.get_json()["id"] == "appr-1"

    # Resolve approval
    r_resolve = client.post(
        "/api/oblivion/approvals/appr-1/resolve",
        headers=auth_headers,
        json={"decision": "approved"},
    )
    assert r_resolve.status_code == 200
    assert r_resolve.get_json()["status"] == "approved"

    # Notifications list
    r_notifs = client.get("/api/oblivion/notifications?unread=true", headers=auth_headers)
    assert r_notifs.status_code == 200
    assert len(r_notifs.get_json()) == 1

    # Single notification
    r_single_notif = client.get("/api/oblivion/notifications/notif-1", headers=auth_headers)
    assert r_single_notif.status_code == 200
    assert r_single_notif.get_json()["id"] == "notif-1"

    # Mark single read
    r_read = client.post("/api/oblivion/notifications/notif-1/read", headers=auth_headers)
    assert r_read.status_code == 200
    assert r_read.get_json()["read"] is True

    # Mark all read
    r_read_all = client.post("/api/oblivion/notifications/read-all", headers=auth_headers)
    assert r_read_all.status_code == 200
    assert r_read_all.get_json()["marked"] == 1


def test_oblivion_connectors_routes(client, auth_headers, monkeypatch):
    """Connectors and credential routes require auth and forward correctly."""
    calls = []

    class FakeConnectorsBridge:
        def request(self, method, path, body=None, headers=None):
            calls.append((method, path, body))
            if path == "/api/connectors" and method == "GET":
                return 200, '[{"name": "github", "enabled": false, "has_key": false}]', "application/json"
            elif path == "/api/connectors/github/key" and method == "POST":
                return 200, '{"ok": true, "name": "github", "has_key": true}', "application/json"
            elif path == "/api/connectors/github/key" and method == "DELETE":
                return 200, '{"ok": true, "name": "github", "has_key": false}', "application/json"
            elif path == "/api/connectors/github/toggle" and method == "POST":
                return 200, '{"name": "github", "enabled": true}', "application/json"
            elif path == "/api/connectors/github/test" and method == "POST":
                return 200, '{"ok": true, "name": "github", "status": "connected"}', "application/json"
            return 404, "Not found", "text/plain"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeConnectorsBridge())

    # Unauthorized requests fail with 403
    assert client.get("/api/oblivion/connectors").status_code == 403
    assert client.post("/api/oblivion/connectors/github/key").status_code == 403
    assert client.delete("/api/oblivion/connectors/github/key").status_code == 403
    assert client.post("/api/oblivion/connectors/github/toggle").status_code == 403
    assert client.post("/api/oblivion/connectors/github/test").status_code == 403

    # List connectors
    r_list = client.get("/api/oblivion/connectors", headers=auth_headers)
    assert r_list.status_code == 200
    assert len(r_list.get_json()) == 1

    # Save key
    r_key = client.post(
        "/api/oblivion/connectors/github/key",
        headers=auth_headers,
        json={"key": "ghp_mock_token"},
    )
    assert r_key.status_code == 200
    assert r_key.get_json()["has_key"] is True

    # Test connector
    r_test = client.post("/api/oblivion/connectors/github/test", headers=auth_headers)
    assert r_test.status_code == 200
    assert r_test.get_json()["status"] == "connected"

    # Toggle connector
    r_toggle = client.post(
        "/api/oblivion/connectors/github/toggle",
        headers=auth_headers,
        json={"enabled": True},
    )
    assert r_toggle.status_code == 200
    assert r_toggle.get_json()["enabled"] is True

    # Delete key
    r_del = client.delete("/api/oblivion/connectors/github/key", headers=auth_headers)
    assert r_del.status_code == 200
    assert r_del.get_json()["has_key"] is False


def test_oblivion_collections_routes(client, auth_headers, monkeypatch):
    """Test /api/oblivion/collections CRUD, index and search proxy routes."""
    mock_collections = [
        {"id": "col-1", "name": "Papers", "folder_path": "/docs/papers", "status": "idle", "file_count": 5}
    ]

    class FakeCollectionsBridge:
        def request(self, method, path, body=None):
            if path == "/api/collections" and method == "GET":
                return 200, json.dumps(mock_collections), "application/json"
            if path == "/api/collections" and method == "POST":
                return 200, json.dumps({"id": "col-new", "name": body.get("name"), "status": "idle"}), "application/json"
            if path == "/api/collections/col-1" and method == "GET":
                return 200, json.dumps(mock_collections[0]), "application/json"
            if path == "/api/collections/col-1" and method == "DELETE":
                return 200, json.dumps({"deleted": True, "id": "col-1"}), "application/json"
            if path == "/api/collections/col-1/index" and method == "POST":
                return 200, json.dumps({"collection_id": "col-1", "files_scanned": 5, "files_indexed": 5, "files_skipped": 0}), "application/json"
            if path == "/api/collections/col-1/documents" and method == "GET":
                return 200, json.dumps([{"id": "doc-1", "file_name": "intro.pdf"}]), "application/json"
            if "/api/collections/search" in path and method == "GET":
                return 200, json.dumps([{"file_name": "intro.pdf", "page_number": 1, "snippet": "...deep learning..."}]), "application/json"
            return 404, '{"error":"not found"}', "application/json"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeCollectionsBridge())

    # Auth check
    assert client.get("/api/oblivion/collections").status_code == 403
    assert client.post("/api/oblivion/collections").status_code == 403
    assert client.get("/api/oblivion/collections/col-1").status_code == 403
    assert client.delete("/api/oblivion/collections/col-1").status_code == 403
    assert client.post("/api/oblivion/collections/col-1/index").status_code == 403
    assert client.get("/api/oblivion/collections/col-1/documents").status_code == 403
    assert client.get("/api/oblivion/collections/search?q=test").status_code == 403

    # Authenticated calls
    r_list = client.get("/api/oblivion/collections", headers=auth_headers)
    assert r_list.status_code == 200
    assert len(r_list.get_json()) == 1

    r_create = client.post("/api/oblivion/collections", headers=auth_headers, json={"name": "New Col", "folder_path": "/tmp"})
    assert r_create.status_code == 200
    assert r_create.get_json()["name"] == "New Col"

    r_get = client.get("/api/oblivion/collections/col-1", headers=auth_headers)
    assert r_get.status_code == 200
    assert r_get.get_json()["id"] == "col-1"

    r_index = client.post("/api/oblivion/collections/col-1/index", headers=auth_headers)
    assert r_index.status_code == 200
    assert r_index.get_json()["files_indexed"] == 5

    r_docs = client.get("/api/oblivion/collections/col-1/documents", headers=auth_headers)
    assert r_docs.status_code == 200
    assert r_docs.get_json()[0]["file_name"] == "intro.pdf"

    r_search = client.get("/api/oblivion/collections/search?q=deep", headers=auth_headers)
    assert r_search.status_code == 200
    assert r_search.get_json()[0]["page_number"] == 1

    r_del = client.delete("/api/oblivion/collections/col-1", headers=auth_headers)
    assert r_del.status_code == 200
    assert r_del.get_json()["deleted"] is True


def test_oblivion_files_open_route(client, auth_headers, monkeypatch):
    """Test /api/oblivion/files/open proxy route with authentication and mock responses."""
    class FakeFilesBridge:
        def post(self, path, body):
            if path == "/api/files/open":
                if not body or "path" not in body or not body.get("path"):
                    return 400, json.dumps({"error": "missing path"})
                p = body["path"]
                if "nonexistent" in p:
                    return 404, json.dumps({"error": "file not found"})
                if p.endswith(".exe") or p.endswith(".bat"):
                    return 403, json.dumps({"error": "executable files cannot be opened"})
                return 200, json.dumps({"opened": True, "path": p})
            return 404, json.dumps({"error": "not found"})

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeFilesBridge())

    # 1. Unauthorized
    assert client.post("/api/oblivion/files/open", json={"path": "doc.pdf"}).status_code == 403

    # 2. Missing body / path -> 400
    r_bad = client.post("/api/oblivion/files/open", headers=auth_headers, json={})
    assert r_bad.status_code == 400

    # 3. Nonexistent file -> 404
    r_notfound = client.post("/api/oblivion/files/open", headers=auth_headers, json={"path": "nonexistent.pdf"})
    assert r_notfound.status_code == 404

    # 4. Executable file -> 403
    r_exe = client.post("/api/oblivion/files/open", headers=auth_headers, json={"path": "hack.exe"})
    assert r_exe.status_code == 403

    # 5. Valid file -> 200
    r_ok = client.post("/api/oblivion/files/open", headers=auth_headers, json={"path": "D:/Jarvis/docs/whitepaper.md"})
    assert r_ok.status_code == 200
    assert r_ok.get_json()["opened"] is True


def test_oblivion_untrusted_status_and_clear(client, auth_headers, monkeypatch):
    """GET and POST /api/untrusted/status and /clear endpoints."""
    class FakeUntrustedBridge:
        def __init__(self):
            self.active = True
            self.sources = ["web_fetch (https://evil.site)"]

        def request(self, method, path, body=None):
            if path in ("/api/untrusted/status", "/api/oblivion/untrusted/status"):
                return 200, json.dumps({"untrusted_content": self.active, "sources": self.sources}), "application/json"
            if path in ("/api/untrusted/clear", "/api/oblivion/untrusted/clear"):
                self.active = False
                self.sources = []
                return 200, json.dumps({"ok": True, "untrusted_content": False}), "application/json"
            return 404, json.dumps({"error": "not found"}), "application/json"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeUntrustedBridge())

    # Unauthorized
    assert client.get("/api/oblivion/untrusted/status").status_code == 403
    assert client.post("/api/oblivion/untrusted/clear").status_code == 403

    # Authorized GET status
    r_status = client.get("/api/oblivion/untrusted/status", headers=auth_headers)
    assert r_status.status_code == 200
    data = r_status.get_json()
    assert data["untrusted_content"] is True
    assert len(data["sources"]) == 1

    # Authorized POST clear
    r_clear = client.post("/api/oblivion/untrusted/clear", headers=auth_headers, json={})
    assert r_clear.status_code == 200
    assert r_clear.get_json()["untrusted_content"] is False

    # Check status again
    r_status2 = client.get("/api/oblivion/untrusted/status", headers=auth_headers)
    assert r_status2.status_code == 200
    assert r_status2.get_json()["untrusted_content"] is False
    assert len(r_status2.get_json()["sources"]) == 0


def test_oblivion_secrets_status_and_toggle(client, auth_headers, monkeypatch):
    """GET and POST /api/secrets/status and /toggle endpoints."""
    class FakeSecretsBridge:
        def __init__(self):
            self.enabled = True
            self.count = 2

        def request(self, method, path, body=None):
            if path in ("/api/secrets/status", "/api/oblivion/secrets/status"):
                return 200, json.dumps({"secrets_scan_enabled": self.enabled, "secrets_detected_count": self.count}), "application/json"
            if path in ("/api/secrets/toggle", "/api/oblivion/secrets/toggle"):
                self.enabled = not self.enabled
                return 200, json.dumps({"ok": True, "message": f"Secrets scanner is now: {'ENABLED' if self.enabled else 'DISABLED'}"}), "application/json"
            return 404, json.dumps({"error": "not found"}), "application/json"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeSecretsBridge())

    # Unauthorized
    assert client.get("/api/oblivion/secrets/status").status_code == 403
    assert client.post("/api/oblivion/secrets/toggle").status_code == 403

    # Authorized GET status
    r_status = client.get("/api/oblivion/secrets/status", headers=auth_headers)
    assert r_status.status_code == 200
    data = r_status.get_json()
    assert data["secrets_scan_enabled"] is True
    assert data["secrets_detected_count"] == 2

    # Authorized POST toggle
    r_toggle = client.post("/api/oblivion/secrets/toggle", headers=auth_headers, json={})
    assert r_toggle.status_code == 200
    assert r_toggle.get_json()["ok"] is True

    # Check status again
    r_status2 = client.get("/api/oblivion/secrets/status", headers=auth_headers)
    assert r_status2.status_code == 200
    assert r_status2.get_json()["secrets_scan_enabled"] is False


def test_oblivion_network_allow_list_endpoints(client, auth_headers, monkeypatch):
    """GET and POST /api/network/status, /toggle, and /allow endpoints."""
    class FakeNetworkBridge:
        def __init__(self):
            self.enabled = False
            self.domains = ["github.com", "crates.io"]

        def request(self, method, path, body=None):
            if path in ("/api/network/status", "/api/oblivion/network/status"):
                return 200, json.dumps({"network_allow_list_enabled": self.enabled, "allowed_domains": self.domains}), "application/json"
            if path in ("/api/network/toggle", "/api/oblivion/network/toggle"):
                self.enabled = not self.enabled
                return 200, json.dumps({"ok": True, "message": f"Network allow list toggled ({'enabled' if self.enabled else 'disabled'})"}), "application/json"
            if path in ("/api/network/allow", "/api/oblivion/network/allow"):
                d = (body or {}).get("domain", "")
                if d and d not in self.domains:
                    self.domains.append(d)
                return 200, json.dumps({"ok": True, "domain": d}), "application/json"
            return 404, json.dumps({"error": "not found"}), "application/json"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeNetworkBridge())

    # Unauthorized
    assert client.get("/api/oblivion/network/status").status_code == 403
    assert client.post("/api/oblivion/network/toggle").status_code == 403
    assert client.post("/api/oblivion/network/allow").status_code == 403

    # Authorized GET status
    r_status = client.get("/api/oblivion/network/status", headers=auth_headers)
    assert r_status.status_code == 200
    data = r_status.get_json()
    assert data["network_allow_list_enabled"] is False
    assert len(data["allowed_domains"]) == 2

    # Authorized POST toggle
    r_toggle = client.post("/api/oblivion/network/toggle", headers=auth_headers, json={})
    assert r_toggle.status_code == 200
    assert r_toggle.get_json()["ok"] is True

    # Authorized POST allow
    r_allow = client.post("/api/oblivion/network/allow", headers=auth_headers, json={"domain": "docs.rs"})
    assert r_allow.status_code == 200
    assert r_allow.get_json()["domain"] == "docs.rs"

    # Status shows updated
    r_status2 = client.get("/api/oblivion/network/status", headers=auth_headers)
    assert r_status2.status_code == 200
    assert r_status2.get_json()["network_allow_list_enabled"] is True
    assert "docs.rs" in r_status2.get_json()["allowed_domains"]


def test_oblivion_worktrees_bridge_endpoints(client, auth_headers, monkeypatch):
    """GET and POST /api/oblivion/worktrees* endpoints."""
    class FakeWorktreesBridge:
        def __init__(self):
            self.worktrees = [
                {
                    "id": "wt-101",
                    "task_name": "fix-login-bug",
                    "branch": "subagent/wt-101-fix-login-bug",
                    "base_branch": "main",
                    "path": "/tmp/wt-101",
                    "status": "ready_for_review",
                    "created_at": "2026-11-22T10:00:00Z",
                    "diff_stat": "auth.py | 2 +-\n 1 file changed, 1 insertion(+), 1 deletion(-)",
                }
            ]

        def request(self, method, path, body=None):
            if path in ("/api/worktrees", "/api/oblivion/worktrees"):
                if method == "GET":
                    return 200, json.dumps(self.worktrees), "application/json"
                if method == "POST":
                    new_wt = {
                        "id": "wt-102",
                        "task_name": (body or {}).get("task_name", "task"),
                        "branch": "subagent/wt-102-task",
                        "base_branch": "main",
                        "path": "/tmp/wt-102",
                        "status": "running",
                        "created_at": "2026-11-22T10:05:00Z",
                        "diff_stat": None,
                    }
                    self.worktrees.append(new_wt)
                    return 200, json.dumps(new_wt), "application/json"
            if path.startswith("/api/worktrees/") and path.endswith("/diff"):
                return 200, json.dumps({"id": "wt-101", "diff": "+    return True\n-    return False"}), "application/json"
            if path.startswith("/api/worktrees/") and path.endswith("/merge"):
                return 200, json.dumps({"id": "wt-101", "status": "merged", "success": True}), "application/json"
            if path.startswith("/api/worktrees/") and path.endswith("/reject"):
                return 200, json.dumps({"id": "wt-101", "status": "rejected", "success": True}), "application/json"
            return 404, json.dumps({"error": "not found"}), "application/json"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeWorktreesBridge())

    # Unauthorized
    assert client.get("/api/oblivion/worktrees").status_code == 403
    assert client.get("/api/oblivion/worktrees/wt-101/diff").status_code == 403
    assert client.post("/api/oblivion/worktrees/wt-101/merge").status_code == 403
    assert client.post("/api/oblivion/worktrees/wt-101/reject").status_code == 403

    # Authorized GET list
    r_list = client.get("/api/oblivion/worktrees", headers=auth_headers)
    assert r_list.status_code == 200
    wts = r_list.get_json()
    assert len(wts) == 1
    assert wts[0]["id"] == "wt-101"
    assert wts[0]["status"] == "ready_for_review"

    # Authorized GET diff
    r_diff = client.get("/api/oblivion/worktrees/wt-101/diff", headers=auth_headers)
    assert r_diff.status_code == 200
    assert "+    return True" in r_diff.get_json()["diff"]

    # Authorized POST merge
    r_merge = client.post("/api/oblivion/worktrees/wt-101/merge", headers=auth_headers)
    assert r_merge.status_code == 200
    assert r_merge.get_json()["success"] is True

    # Authorized POST reject
    r_rej = client.post("/api/oblivion/worktrees/wt-101/reject", headers=auth_headers)
    assert r_rej.status_code == 200
    assert r_rej.get_json()["status"] == "rejected"


def test_oblivion_gallery_routes(client, auth_headers, monkeypatch):
    """Test /api/oblivion/gallery* proxy routes with authentication and mock responses."""
    class FakeGalleryBridge:
        def request(self, method, path, body=None, timeout=30):
            if path == "/api/gallery" and method == "GET":
                return 200, json.dumps([
                    {
                        "id": "skill:security-review",
                        "item_type": "skill",
                        "name": "security-review",
                        "display_name": "Security Review",
                        "description": "Scan code for vulnerabilities",
                        "category": "Code Quality",
                        "version": "1.0.0",
                        "status": "available",
                        "permissions": [{"category": "Filesystem", "name": "Read", "description": "Read files", "level": "safe"}]
                    },
                    {
                        "id": "connector:github",
                        "item_type": "connector",
                        "name": "github",
                        "display_name": "GitHub",
                        "description": "GitHub MCP Connector",
                        "category": "Integration",
                        "version": "1.0.0",
                        "status": "installed",
                        "permissions": [{"category": "Network", "name": "API Endpoint", "description": "api.githubcopilot.com", "level": "moderate"}]
                    }
                ]), "application/json"
            elif path == "/api/gallery/skill:security-review/permissions" and method == "GET":
                return 200, json.dumps([
                    {"category": "Filesystem", "name": "Read Workspace Files", "description": "Read only", "level": "safe"}
                ]), "application/json"
            elif path == "/api/gallery/skill:security-review/install" and method == "POST":
                return 200, json.dumps({
                    "id": "skill:security-review",
                    "status": "installed"
                }), "application/json"
            elif path == "/api/gallery/skill:security-review/update" and method == "POST":
                return 200, json.dumps({
                    "id": "skill:security-review",
                    "status": "installed"
                }), "application/json"
            elif path == "/api/gallery/skill:security-review/remove" and method == "POST":
                return 200, json.dumps({
                    "id": "skill:security-review",
                    "status": "available"
                }), "application/json"
            return 404, json.dumps({"error": "not found"}), "application/json"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeGalleryBridge())

    # Unauthorized calls return 403
    assert client.get("/api/oblivion/gallery").status_code == 403
    assert client.get("/api/oblivion/gallery/skill:security-review/permissions").status_code == 403
    assert client.post("/api/oblivion/gallery/skill:security-review/install").status_code == 403
    assert client.post("/api/oblivion/gallery/skill:security-review/update").status_code == 403
    assert client.post("/api/oblivion/gallery/skill:security-review/remove").status_code == 403

    # Authorized GET list
    r_list = client.get("/api/oblivion/gallery", headers=auth_headers)
    assert r_list.status_code == 200
    items = r_list.get_json()
    assert len(items) == 2
    assert items[0]["name"] == "security-review"
    assert items[1]["name"] == "github"

    # Authorized GET permissions preview
    r_perms = client.get("/api/oblivion/gallery/skill:security-review/permissions", headers=auth_headers)
    assert r_perms.status_code == 200
    perms = r_perms.get_json()
    assert len(perms) == 1
    assert perms[0]["level"] == "safe"

    # Authorized POST install
    r_inst = client.post("/api/oblivion/gallery/skill:security-review/install", headers=auth_headers)
    assert r_inst.status_code == 200
    assert r_inst.get_json()["status"] == "installed"

    # Authorized POST update
    r_upd = client.post("/api/oblivion/gallery/skill:security-review/update", headers=auth_headers)
    assert r_upd.status_code == 200
    assert r_upd.get_json()["status"] == "installed"

    # Authorized POST remove
    r_rem = client.post("/api/oblivion/gallery/skill:security-review/remove", headers=auth_headers)
    assert r_rem.status_code == 200
    assert r_rem.get_json()["status"] == "available"


def test_oblivion_evals_routes(client, auth_headers, monkeypatch):
    """Test /api/oblivion/evals* proxy routes with authentication and mock responses."""
    class FakeEvalsBridge:
        def request(self, method, path, data=None, content_type=None, timeout=30):
            if path == "/api/evals/report" and method == "GET":
                return 200, json.dumps({
                    "period_start": "2026-11-21T00:00:00Z",
                    "period_end": "2026-11-28T00:00:00Z",
                    "days": 7,
                    "total_runs": 10,
                    "total_passed": 9,
                    "total_failed": 1,
                    "overall_pass_rate": 90.0,
                    "by_model": [{"model": "groq/llama-3.3-70b", "total": 10, "passed": 9, "failed": 1, "pass_rate": 90.0}],
                    "by_skill": [{"skill": "refactor", "total": 5, "passed": 5, "failed": 0, "pass_rate": 100.0}],
                    "by_model_skill": [],
                    "recent_failures": []
                }), "application/json"
            elif path == "/api/evals/save" and method == "POST":
                return 200, json.dumps({
                    "task_id": "81-failed-test-case",
                    "task_dir": "evals/tasks/81-failed-test-case",
                    "prompt": "Fix bug",
                    "skill": "refactor",
                    "model": "groq/llama-3.3-70b",
                    "source_run_id": "20261128-120000",
                    "created_at": "2026-11-28T12:00:00Z"
                }), "application/json"
            elif path == "/api/evals/failed" and method == "GET":
                return 200, json.dumps([
                    {
                        "run_id": "20261128-120000",
                        "timestamp": "2026-11-28T12:00:00Z",
                        "model": "groq/llama-3.3-70b",
                        "skill": "refactor",
                        "prompt": "Fix bug",
                        "outcome": "error",
                        "error": "syntax error",
                        "already_saved": False
                    }
                ]), "application/json"
            elif path == "/api/evals/saved" and method == "GET":
                return 200, json.dumps([
                    {
                        "task_id": "81-failed-test-case",
                        "task_dir": "evals/tasks/81-failed-test-case",
                        "prompt": "Fix bug",
                        "skill": "refactor",
                        "model": "groq/llama-3.3-70b",
                        "source_run_id": "20261128-120000",
                        "created_at": "2026-11-28T12:00:00Z"
                    }
                ]), "application/json"
            return 404, json.dumps({"error": "not found"}), "application/json"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeEvalsBridge())

    # Unauthorized calls return 403
    assert client.get("/api/oblivion/evals/report").status_code == 403
    assert client.post("/api/oblivion/evals/save").status_code == 403
    assert client.get("/api/oblivion/evals/failed").status_code == 403
    assert client.get("/api/oblivion/evals/saved").status_code == 403

    # Authorized GET report
    r_rep = client.get("/api/oblivion/evals/report", headers=auth_headers)
    assert r_rep.status_code == 200
    report = r_rep.get_json()
    assert report["overall_pass_rate"] == 90.0
    assert report["total_runs"] == 10

    # Authorized POST save
    r_save = client.post("/api/oblivion/evals/save", headers=auth_headers, json={"run_id": "20261128-120000"})
    assert r_save.status_code == 200
    assert r_save.get_json()["task_id"] == "81-failed-test-case"

    # Authorized GET failed
    r_failed = client.get("/api/oblivion/evals/failed", headers=auth_headers)
    assert r_failed.status_code == 200
    assert len(r_failed.get_json()) == 1

    # Authorized GET saved
    r_saved = client.get("/api/oblivion/evals/saved", headers=auth_headers)
    assert r_saved.status_code == 200
    assert len(r_saved.get_json()) == 1


def test_oblivion_phone_routes(client, auth_headers, monkeypatch):
    class FakePhoneBridge:
        def running(self):
            return True

        def request(self, method, path, data=None, content_type=None):
            if path == "/phone" and method == "GET":
                return 200, "<html>Jarvis Phone Link</html>", "text/html"
            if path == "/api/phone/qr" and method == "GET":
                return 200, json.dumps({"code": "12345678", "url": "http://192.168.1.10:7878/phone?code=12345678", "svg": "<svg></svg>"}), "application/json"
            if path == "/api/phone/pair" and method == "POST":
                return 200, json.dumps({"success": True, "token": "phone-token-xyz", "device_id": "phone-1"}), "application/json"
            if path == "/api/phone/status" and method == "GET":
                return 200, json.dumps({"paired_devices_count": 1, "local_ip": "192.168.1.10"}), "application/json"
            if path == "/api/phone/unpair" and method == "POST":
                return 200, json.dumps({"success": True}), "application/json"
            return 404, json.dumps({"error": "not found"}), "application/json"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakePhoneBridge())

    # GET /phone is public
    r_page = client.get("/phone")
    assert r_page.status_code == 200
    assert "Jarvis Phone Link" in r_page.get_data(as_text=True)

    # Unauthorized calls to protected management endpoints return 403
    assert client.get("/api/oblivion/phone/qr").status_code == 403
    assert client.get("/api/oblivion/phone/status").status_code == 403
    assert client.post("/api/oblivion/phone/unpair").status_code == 403

    # Authorized GET qr
    r_qr = client.get("/api/oblivion/phone/qr", headers=auth_headers)
    assert r_qr.status_code == 200
    assert r_qr.get_json()["code"] == "12345678"

    # POST pair from mobile (public)
    r_pair = client.post("/api/oblivion/phone/pair", json={"code": "12345678", "device_name": "Pixel"})
    assert r_pair.status_code == 200
    assert r_pair.get_json()["success"] is True

    # Authorized GET status
    r_status = client.get("/api/oblivion/phone/status", headers=auth_headers)
    assert r_status.status_code == 200
    assert r_status.get_json()["paired_devices_count"] == 1

    # Authorized POST unpair
    r_unpair = client.post("/api/oblivion/phone/unpair", headers=auth_headers, json={"device_id": "phone-1"})
    assert r_unpair.status_code == 200
    assert r_unpair.get_json()["success"] is True


def test_oblivion_trace_routes(client, auth_headers, monkeypatch):
    """Traces & replay routes require auth and forward correctly."""
    calls = []

    class FakeTraceBridge:
        def request(self, method, path, data=None, params=None, headers=None, content_type=None):
            calls.append((method, path))
            if path == "/api/traces" and method == "GET":
                return 200, json.dumps([{
                    "run_id": "trace-12345",
                    "prompt": "Inspect codebase",
                    "timestamp": "2026-11-28T12:00:00Z",
                    "duration_ms": 1500,
                    "total_steps": 3,
                    "tool_calls_count": 1,
                    "outcome": "done",
                    "model": "groq/llama-3.3-70b",
                    "file_size": 1024
                }]), "application/json"
            elif path == "/api/traces/trace-12345" and method == "GET":
                return 200, json.dumps({
                    "run_id": "trace-12345",
                    "prompt": "Inspect codebase",
                    "cwd": "d:/Jarvis",
                    "started_at": "2026-11-28T12:00:00Z",
                    "duration_ms": 1500,
                    "outcome": "done",
                    "total_steps": 3,
                    "tool_calls_count": 1,
                    "prompt_tokens": 100,
                    "completion_tokens": 50,
                    "steps": [
                        {
                            "index": 0,
                            "timestamp": "2026-11-28T12:00:00Z",
                            "offset_ms": 0,
                            "step_type": "start",
                            "title": "User Prompt",
                            "summary": "Inspect codebase",
                            "is_error": False
                        },
                        {
                            "index": 1,
                            "timestamp": "2026-11-28T12:00:01Z",
                            "offset_ms": 500,
                            "step_type": "tool",
                            "title": "Tool: read_file",
                            "summary": "Read file README.md (20ms)",
                            "tool_name": "read_file",
                            "tool_args": "README.md",
                            "tool_output": "# Title",
                            "is_error": False
                        },
                        {
                            "index": 2,
                            "timestamp": "2026-11-28T12:00:02Z",
                            "offset_ms": 1500,
                            "step_type": "turn_end",
                            "title": "Turn Finished: done",
                            "summary": "Completed successfully",
                            "is_error": False
                        }
                    ]
                }), "application/json"
            return 404, json.dumps({"error": "not found"}), "application/json"

    monkeypatch.setitem(app.config, "OBLIVION_BRIDGE", FakeTraceBridge())

    # Unauthorized calls return 403
    assert client.get("/api/oblivion/traces").status_code == 403
    assert client.get("/api/oblivion/traces/trace-12345").status_code == 403

    # Authorized GET /api/oblivion/traces
    r_list = client.get("/api/oblivion/traces", headers=auth_headers)
    assert r_list.status_code == 200
    summaries = r_list.get_json()
    assert len(summaries) == 1
    assert summaries[0]["run_id"] == "trace-12345"

    # Authorized GET /api/oblivion/traces/<id>
    r_detail = client.get("/api/oblivion/traces/trace-12345", headers=auth_headers)
    assert r_detail.status_code == 200
    run = r_detail.get_json()
    assert run["run_id"] == "trace-12345"
    assert run["total_steps"] == 3
    assert run["steps"][1]["tool_name"] == "read_file"

    # Test alias /api/traces
    r_alias = client.get("/api/traces", headers=auth_headers)
    assert r_alias.status_code == 200
    assert len(r_alias.get_json()) == 1


def false_or_true(val):
    return val
