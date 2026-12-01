#!/bin/bash
set -e -o pipefail

# do not ask anything
export DEBIAN_FRONTEND=noninteractive

export LANG=C

# Retained legacy-image account setup; Debian Installer replaces this path.
systemctl enable ssh
systemctl disable apt-daily
systemctl disable apt-daily-upgrade
systemctl disable apt-daily-upgrade.timer

useradd -c ${2} -d /home/${2} -m -p '$6$sEhhlter$njAiCsaYr7lveaAQCmsABlrGbrVip/lcBUlY2M9DUHfaUh0zSLfcJ4mN0BDqH7bg/2BITbp7BK3qPf8zR.3Ad0' -s /bin/bash ${2}
usermod -a -G sudo ${2}
usermod -a -G audio ${2}
usermod -a -G video ${2}
usermod -a -G render ${2}

# setup locale info for en-us
sed -i 's,# en_US ISO-8859-1,en_US ISO-8859-1,g;s,# en_US.UTF-8 UTF-8,en_US.UTF-8 UTF-8,g' /etc/locale.gen
locale-gen

apt-get -yq auto-remove
if [ "${IB_KEEP_APT_CACHE:-}" != 1 ]; then apt-get clean; fi
