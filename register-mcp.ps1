$ErrorActionPreference = "Stop"
$script = Join-Path $PSScriptRoot "register_mcp.py"
& python $script @args
exit $LASTEXITCODE
