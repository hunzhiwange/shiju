"""Local ACP peer. Persist only synthetic control IDs, never request bodies."""
import json
from pathlib import Path
import sys
import uuid

root = Path(__file__).parent


def send(**frame):
    print(json.dumps(dict(jsonrpc="2.0", **frame)), flush=True)


def select(key, category, current, choices):
    return dict(id=key, name=key, category=category, type="select", currentValue=current,
                options=[dict(value=v, name=v) for v in choices])


def catalog():
    if (root / "empty").exists():
        return []
    models = ["base"] if (root / "changed").exists() else ["base", "org/model:high"]
    return [select("engine", "model", model, models),
            select("effort", "thought_level", effort,
                   ["low", "high"] if model == "base" else ["normal", "max"])]


for line in sys.stdin:
    req = json.loads(line)
    if "id" not in req or "method" not in req:
        continue
    method, params = req["method"], req.get("params", {})
    result = {}
    if method == "initialize":
        result = dict(protocolVersion=1, agentCapabilities=dict(loadSession=True), authMethods=[])
    elif method in ("session/new", "session/load", "session/resume"):
        session = params.get("sessionId", str(uuid.uuid4()))
        model, effort = "base", "low"
        if method == "session/new":
            result["sessionId"] = session
        result["modes"] = dict(currentModeId="default",
                               availableModes=[dict(id="default", name="Default")])
        result["configOptions"] = catalog()
    elif method == "session/set_config_option":
        key, value = params["configId"], params["value"]
        assert value in [v["value"] for o in catalog() if o["id"] == key for v in o["options"]]
        if key == "engine":
            model = value
            effort = "low" if model == "base" else "normal"
        elif not (root / "ignore-effort").exists():
            effort = value
        with (root / "controls").open("a") as log:
            print(key, value, file=log)
        result = dict(configOptions=catalog())
    elif method == "session/prompt":
        with (root / "turns").open("a") as log:
            print(json.dumps([model, effort]), file=log)
        answer = json.dumps(dict(title="Fixture", description="Preview", children=[]))
        send(method="session/update", params=dict(sessionId=session, update=dict(
            sessionUpdate="agent_message_chunk", content=dict(type="text", text=answer))))
        result = dict(stopReason="end_turn")
    elif method != "session/set_mode":
        send(id=req["id"], error=dict(code=-32601, message="unsupported"))
        continue
    send(id=req["id"], result=result)
