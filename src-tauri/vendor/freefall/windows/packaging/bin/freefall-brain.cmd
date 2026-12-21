@echo off
rem freefall-brain.cmd on PATH (public #1105): the installer puts only bin\ on
rem PATH, and the brain launcher sits one folder up, next to brain\. This runs
rem it, so "freefall-brain.cmd" works by name in any new terminal. Arguments
rem go through, e.g. --port 8799.
"%~dp0..\freefall-brain.cmd" %*
