#!/bin/sh
# preseed.cfg turns off apt-setup's network mirror and update services. Give
# the installed system Debian's archive, updates and security updates, unless
# the Software selection already added them. Not refreshed here: the network
# may be absent; APT reads them at the first update.
# Runs before Debian's 10apt-cdrom-setup disables the medium's entry.
set -eu
# shellcheck source=systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/debian-sources.sh
. /usr/lib/tillyos/debian-sources.sh
enable_debian_sources
