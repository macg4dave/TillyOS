#!/bin/sh
# Diagnostic media: the last finish-install hook. Stop the log writer
# (diagnostic-volume.sh), which takes a final snapshot and unmounts its partition, so
# the reboot does not cut a write short. Never fails the installation.
pidfile=/run/tillyos-log.pid
[ -f "$pidfile" ] || exit 0
# The writer may already have exited; that is not an error.
pid=$(cat "$pidfile") || exit 0
case "$pid" in ''|0*|1|*[!0-9]*) exit 0 ;; esac
kill -TERM "$pid" 2>/dev/null || exit 0
waited=0
while [ -f "$pidfile" ] && [ "$waited" -lt 20 ]; do
    sleep 1
    waited=$((waited + 1))
done
exit 0
