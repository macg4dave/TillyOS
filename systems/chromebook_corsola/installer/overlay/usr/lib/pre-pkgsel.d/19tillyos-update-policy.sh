#!/bin/sh

. /usr/share/debconf/confmodule

# Ask at the normal install priority. Debian's 20update-policy hook
# uses the answer to configure the target.
db_input high pkgsel/update-policy || true
# GO takes no arguments.
# shellcheck disable=SC2119
db_go || true
