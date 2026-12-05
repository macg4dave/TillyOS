# Sourced in the test initrd after the installer starts syslogd. Only emit
# package identifiers and fixed messages so CI never needs the raw guest log.
if [ -c /dev/ttyAMA0 ] && [ -r /var/log/syslog ]; then
    (
        printf '\nTILLYOS-PROGRESS installer startup\n'
        tail -n +1 -f /var/log/syslog | awk -F "'" '
            /main-menu\[[0-9]+\].*Menu item / && $2 ~ /^[a-z0-9][a-z0-9+.-]*$/ {
                state = ($3 ~ /failed/) ? "failed" : "selected"
                print "TILLYOS-PROGRESS " state " " $2
                fflush()
            }
            /pkgsel: starting tasksel/ {
                print "TILLYOS-PROGRESS tasksel started"
                fflush()
            }
            /in-target: Setting up [a-z0-9][a-z0-9+.-]*(:[a-z0-9-]+)? \(/ {
                if (++configured % 100 == 0) {
                    print "TILLYOS-PROGRESS configured " configured " target packages"
                    fflush()
                }
            }
        '
    ) </dev/null >/dev/ttyAMA0 2>/dev/null &
fi
