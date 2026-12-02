"""Check that the Windows gateway keeps Junie closed pending a reviewed launch."""

import json
import sys
from urllib.error import HTTPError

AGENT = "junie"
INSTALL = f"/desktop/acp-install/{AGENT}"
SOURCES = f"/acp-model-source/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
MODEL_SOURCES = ("cli_local", "session_model")


def reject(context, check, route, method, reason, category, body=None):
    try:
        context.request(route, body, method=method)
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.load(error).get("error") == reason, category)
    else:
        check(False, category)


def run(context):
    # Keep the verifier's failure type when it runs as __main__.
    verifier = sys.modules[type(context).__module__]
    check = verifier.check
    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is False and instructions["commands"] == [],
          "junie_unreviewed_install_advertised")
    spec = json.loads(context.request("/global/config/acp/defaults"))[AGENT]
    check(spec["command"] == "" and spec.get("args", []) == [],
          "junie_unverified_launcher_exposed")
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(installed.get(AGENT) is False, "junie_unreviewed_install_discovered")
    reject(context, check, INSTALL, "POST", NO_ARTIFACT, "junie_install_not_rejected")

    options = json.loads(context.request(SOURCES))
    capabilities = options["model_source_capabilities"]
    check(options["connected"] is False and len(capabilities) == len(MODEL_SOURCES)
          and {row["source"] for row in capabilities} == set(MODEL_SOURCES)
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in capabilities), "junie_unreviewed_model_source_advertised")
    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    for source in MODEL_SOURCES:
        reject(context, check, route, "PUT", NO_MODEL_SOURCE,
               f"junie_{source}_not_rejected", {"agent": AGENT, "selection": {"source": source}})

    raise verifier.Failure("junie_windows_archive_layout_unsupported")
