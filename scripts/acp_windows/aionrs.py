"""Check the Windows AionRS gateway gates until reviewed native artifacts exist."""

import json
import sys
from urllib.error import HTTPError

AGENT = "aionrs"
INSTALL = f"/desktop/acp-install/{AGENT}"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
MODEL_SOURCE = f"/acp-model-source/{AGENT}"
NO_ARTIFACT = "当前 Windows 架构暂无受审 ACP 托管制品"


def run(context):
    # The CLI defines Failure in __main__. Use the verifier that owns this Context.
    check = sys.modules[type(context).__module__].check
    install = json.loads(context.request(INSTALL))
    check(install["supported"] is False and install["commands"] == [],
          "aionrs_unreviewed_install_advertised")
    check(install.get("unavailable_reason") == NO_ARTIFACT, "aionrs_install_diagnostic_reason")
    try:
        context.request(INSTALL, method="POST")
    except HTTPError as error:
        with error:
            check(error.code == 400, "aionrs_install_rejection_status")
            body = json.load(error)
            check(body.get("error") == NO_ARTIFACT, "aionrs_install_rejection_reason")
    else:
        check(False, "aionrs_unreviewed_install_allowed")

    defaults = json.loads(context.request(DEFAULTS)).get(AGENT, {})
    check(defaults.get("command") == "" and defaults.get("args", []) == [],
          "aionrs_unreviewed_launch_advertised")
    installed = json.loads(context.request(INSTALLED))
    check(installed.get(AGENT) is False, "aionrs_unreviewed_install_discovered")

    sources = json.loads(context.request(MODEL_SOURCE))["model_source_capabilities"]
    check(len(sources) == 2 and {row["source"] for row in sources} == {"cli_local", "session_model"}
          and all(row["status"] == "unsupported" and row["reason"] == "unsupported_cli"
                  for row in sources), "aionrs_unreviewed_model_source_advertised")

    # Correct rejection is a negative baseline. Deep acceptance still needs native proof.
    check(False, "aionrs_reviewed_windows_artifacts_missing")
