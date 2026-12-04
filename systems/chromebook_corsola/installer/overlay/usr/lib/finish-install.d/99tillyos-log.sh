#!/bin/sh
# Diagnostic media: the last finish-install hook. Stop the log writer
# (diagnostic-log.sh), which makes a final copy and unmounts its partition, so
# the reboot does not cut a write short. Never fails the installation.
pidfile=/run/tillyos-log.pid
[ -f "$pidfile" ] || exit 0
# The writer may already have exited; that is not an error.
kill -TERM "$(cat "$pidfile")" 2>/dev/null || true
waited=0
while [ -f "$pidfile" ] && [ "$waited" -lt 20 ]; do
    sleep 1
    waited=$((waited + 1))
done
exit 0
