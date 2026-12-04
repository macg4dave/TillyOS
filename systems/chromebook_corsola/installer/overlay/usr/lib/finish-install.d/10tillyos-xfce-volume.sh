#!/bin/sh
set -eu

[ -f /target/usr/share/xfce4/panel/plugins/pulseaudio.desktop ] || exit 0
panel=/target/etc/xdg/xfce4/panel/default.xml
[ -f "$panel" ] || exit 0
grep -q 'value="pulseaudio"' "$panel" && exit 0

# Extend Debian's top panel so the plugin handles the XF86 volume keys.
# Check both insertion points and the new ID before changing the file.
if ! grep -Fq '<value type="int" value="10"/>' "$panel" ||
   ! grep -Fq '<property name="plugins" type="empty">' "$panel" ||
   grep -Fq 'name="plugin-19"' "$panel"; then
    logger -t tillyos 'Unexpected Xfce default panel layout; volume plugin was not added'
    exit 0
fi
sed -i '
/<value type="int" value="10"\/>/a\
        <value type="int" value="19"/>
/<property name="plugins" type="empty">/a\
    <property name="plugin-19" type="string" value="pulseaudio">\
      <property name="enable-keyboard-shortcuts" type="bool" value="true"/>\
    </property>
' "$panel"
