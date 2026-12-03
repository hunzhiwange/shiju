"""Prepare the Linux restricted MCP candidate from a staged Auggie v2 bundle."""

import argparse
import hashlib
from pathlib import Path

V2_DIGESTS = {
    "augment.mjs": "c8d0c76c7ef7eaa1a4837f7cda2eec3eeecd9d8bf28da2db9697993d98300ba9",
    "session-model.mjs": "7d0afac3f9242e473a40a42f75aebf7bc48fd611aee50f375a04d92afc3fe162",
}
CALL = "y=()=>s.callTool({name:c,arguments:i},t.laxCallToolResultSchema,A);"
CALL_WITH_ID = (
    "y=()=>{let params={name:c,arguments:i};"
    'if(process.platform==="linux"&&process.env.SHIJU_AUGGIE_RESTRICTED==="1"){'
    'if(!JSON.parse(process.env.SHIJU_AUGGIE_MCP_TOOLS??"[]").includes(r)'
    '||typeof n!=="string"||!n)throw new Error("Auggie MCP call has no managed identity");'
    'params._meta={"shijuCallId":n}}'
    "return s.callTool(params,t.laxCallToolResultSchema,A)};"
)
FETCH = "await fetch(new URL('v1/chat/completions',c.endpoint),"
UNIX_FETCH = "await shijuUnixRelayFetch(new URL('v1/chat/completions',c.endpoint),"
MCP_TRANSPORT = "_createStreamableHttpTransport(e,n,r){let i=new yZe(new URL(e),{requestInit:{headers:n},...r?{fetch:r}:{}});"
UNIX_MCP_TRANSPORT = '_createStreamableHttpTransport(e,n,r){let i=new yZe(new URL(e),{requestInit:{headers:n},...(process.platform==="linux"&&process.env.SHIJU_AUGGIE_RESTRICTED==="1"?{fetch:shijuAuggieLinuxMcpFetch}:r?{fetch:r}:{})});'
MCP_CONFIG = "async function F5e(t,e,n,r,i,o){let s=_Bt(r),"
UNIX_MCP_CONFIG = 'async function F5e(t,e,n,r,i,o){if(process.platform==="linux"&&process.env.SHIJU_AUGGIE_RESTRICTED==="1")return {mcpServers:shijuAuggieLinuxMcpConfig().servers,warns:[]};let s=_Bt(r),'
MCP_SETTINGS_ACCESS = "it=this.config.tools.mcpConfig&&this.config.tools.mcpConfig.length>0||R?void 0:r,"
# PluginMcpConfigCLI re-reads settings when given an accessor, replacing its
# constructor's server list. The restricted list already came from model.json.
UNIX_MCP_SETTINGS_ACCESS = "it=restricted?void 0:(this.config.tools.mcpConfig&&this.config.tools.mcpConfig.length>0||R?void 0:r),"
BRIDGE_IMPORT = b'import * as shijuAuggie from "./session-model.mjs";\n'


def apply(package):
    package = package.resolve(strict=True)
    files = {}
    for name, digest in V2_DIGESTS.items():
        path = package / name
        if path.is_symlink() or not path.is_file():
            raise RuntimeError("Auggie Linux patch requires regular v2 files")
        files[name] = path.read_bytes()
        if hashlib.sha256(files[name]).hexdigest() != digest:
            raise RuntimeError("Auggie Linux patch requires the reviewed v2 files")
    source = files["augment.mjs"]
    anchor = CALL.encode("ascii")
    if source.count(anchor) != 1:
        raise RuntimeError("Auggie Linux MCP call anchor mismatch")
    for old in (MCP_TRANSPORT.encode("ascii"), MCP_CONFIG.encode("ascii"),
                MCP_SETTINGS_ACCESS.encode("ascii"), BRIDGE_IMPORT):
        if source.count(old) != 1:
            raise RuntimeError("Auggie Linux MCP transport/config anchor mismatch")
    bridge = files["session-model.mjs"]
    fetch = FETCH.encode("ascii")
    if bridge.count(fetch) != 1:
        raise RuntimeError("Auggie Linux model transport anchor mismatch")
    assets = {}
    for name in ("linux-http.mjs", "linux-launch.mjs", "linux-mcp.mjs"):
        path = package / name
        if path.exists() or path.is_symlink():
            raise RuntimeError("Auggie Linux transport destination already exists")
        assets[name] = Path(__file__).with_name(name).read_bytes()
    for name, data in assets.items():
        (package / name).write_bytes(data)
    (package / "session-model.mjs").write_bytes(
        b"import { relayFetch as shijuUnixRelayFetch } from './linux-http.mjs';\n"
        + bridge.replace(fetch, UNIX_FETCH.encode("ascii"), 1))
    source = source.replace(anchor, CALL_WITH_ID.encode("ascii"), 1)
    source = source.replace(MCP_TRANSPORT.encode("ascii"), UNIX_MCP_TRANSPORT.encode("ascii"), 1)
    source = source.replace(MCP_CONFIG.encode("ascii"), UNIX_MCP_CONFIG.encode("ascii"), 1)
    source = source.replace(MCP_SETTINGS_ACCESS.encode("ascii"), UNIX_MCP_SETTINGS_ACCESS.encode("ascii"), 1)
    source = source.replace(BRIDGE_IMPORT, BRIDGE_IMPORT
        + b'import { mcpFetch as shijuAuggieLinuxMcpFetch } from "./linux-http.mjs";\n'
        + b'import { readManagedMcp as shijuAuggieLinuxMcpConfig } from "./linux-mcp.mjs";\n', 1)
    (package / "augment.mjs").write_bytes(source)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    apply(parser.parse_args().package)


if __name__ == "__main__":
    main()
