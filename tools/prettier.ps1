# Runs prettier with the arguments given to this script.
#
# Uses the prettier on the PATH if there is one. Otherwise uses the copy that
# comes with VS Code's Prettier extension, run by VS Code itself acting as
# Node, so Node does not need to be installed. If neither is found, says so
# and succeeds, so that `just fmt` still formats the Rust code.

$installed = Get-Command prettier -ErrorAction SilentlyContinue
if ($installed) {
    & prettier @args
    exit $LASTEXITCODE
}

# VS Code: found through its `code` command, or in the usual install folders.
$candidates = @()
$command = Get-Command code -ErrorAction SilentlyContinue
if ($command) { $candidates += Join-Path (Split-Path (Split-Path $command.Source)) 'Code.exe' }
$candidates += Join-Path $env:LOCALAPPDATA 'Programs\Microsoft VS Code\Code.exe'
$candidates += Join-Path $env:ProgramFiles 'Microsoft VS Code\Code.exe'
$code = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1

# The newest version of the extension.
$bundled = Get-ChildItem "$env:USERPROFILE\.vscode\extensions\esbenp.prettier-vscode-*\node_modules\prettier\bin\prettier.cjs" -ErrorAction SilentlyContinue |
    Sort-Object { [version]($_.FullName -replace '.*prettier-vscode-([\d.]+).*', '$1') } |
    Select-Object -Last 1

if (-not $code -or -not $bundled) {
    Write-Output "fmt: prettier not found, so the Markdown files were not formatted"
    exit 0
}

$env:ELECTRON_RUN_AS_NODE = '1'
# VS Code is a windowed program: piping its output makes PowerShell wait for it
# and show what it prints.
& $code $bundled.FullName @args 2>&1 | ForEach-Object { "$_" }
exit $LASTEXITCODE
