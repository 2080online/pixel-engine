"""Runs one script file through the wrapper of today's LibreSprite MCP server and prints the result text.

    run_today.py <folder of the libresprite-mcp source> <LibreSprite binary> <script file>

The wrapper is `headless.py` of that server: it is what an agent's script meets today (`console.log`, `save`,
`saveAs` and the error line are the server's, not the binary's). The file is loaded alone, so the `mcp`
package is not necessary.
"""
import importlib.util
import sys

source, binary, script = sys.argv[1:4]
spec = importlib.util.spec_from_file_location("ls_headless", source + "/src/libresprite_mcp/headless.py")
module = importlib.util.module_from_spec(spec)
sys.modules["ls_headless"] = module
spec.loader.exec_module(module)
runner = module.HeadlessRunner(binary=binary, timeout=120.0)
try:
    try:
        print(runner.run(open(script, encoding="utf-8").read()), end="")
    except module.HeadlessError as error:
        print("TOOL ERROR: " + str(error))
finally:
    runner.close()
