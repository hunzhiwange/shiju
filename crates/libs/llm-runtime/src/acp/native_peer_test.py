import json
import pathlib
import sys

root = pathlib.Path(__file__).parent
model, effort, fast = "A", "low", False
session = "s"


def select(key, category, current, choices):
    return dict(id=key, name=key, category=category, type="select", currentValue=current,
                options=[dict(value=v, name=v) for v in choices])


def options():
    return [select("engine /模型", "model", model, ["A", "B"]),
            select("effort", "thought_level", effort,
                   ["low", "high"] if model == "A" else ["normal", "max"]),
            dict(id="fast", name="Fast", category="speed", type="boolean", currentValue=fast)]


for line in sys.stdin:
    request = json.loads(line)
    if "id" not in request or "method" not in request:
        continue
    method, p = request["method"], request.get("params", {})
    response = dict(jsonrpc="2.0", id=request["id"])
    if method == "initialize":
        result = dict(protocolVersion=1, agentCapabilities=dict(loadSession=True))
    elif method == "session/new":
        session = "fork" if (root / "fork").exists() else "s"
        result = dict(sessionId=session, configOptions=options())
    elif method in ("session/load", "session/resume"):
        session = p["sessionId"]
        result = dict(configOptions=options())
    elif method == "session/set_config_option":
        key, value = p["configId"], p["value"]
        if key == "engine /模型":
            if value != "A" or not (root / "deny-rollback").exists():
                model = value
                effort = "normal" if model == "B" else "low"
        elif key == "effort":
            assert value in [v["value"] for v in options()[1]["options"]]
            effort = value
        elif key == "fast":
            assert isinstance(value, bool)
            fast = value
        else:
            raise AssertionError(key)
        result = dict(configOptions=options())
    elif method == "session/prompt":
        with (root / "prompts").open("a") as log:
            print(json.dumps([session, model, effort, fast]), file=log)
        result = dict(stopReason="end_turn")
    else:
        response["error"] = dict(code=-32601, message="unsupported")
    if "error" not in response:
        response["result"] = result
    print(json.dumps(response), flush=True)
