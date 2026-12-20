@echo off
setlocal
pushd "%~dp0" || exit /b 1
py -3 -B tests\tooling\build_guard.py %*
set "status=%errorlevel%"
popd
exit /b %status%
