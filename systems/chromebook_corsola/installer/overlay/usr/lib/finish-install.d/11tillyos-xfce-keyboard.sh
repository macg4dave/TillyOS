#!/bin/sh
set -eu

launcher=/usr/share/tillyos-settings/org.tillyos.Keyboard.desktop
panel=/target/etc/xdg/xfce4/panel/default.xml
[ -f "/target$launcher" ] && [ -f "$panel" ] || exit 0
grep -Fq "$launcher" "$panel" && exit 0

# Put the keyboard launcher next to the clock in Debian's top panel.
if ! grep -Fq '<value type="int" value="8"/>' "$panel" ||
   ! grep -Fq '<property name="plugins" type="empty">' "$panel" ||
   grep -Fq 'name="plugin-20"' "$panel"; then
    logger -t tillyos 'Unexpected Xfce default panel layout; keyboard launcher was not added'
    exit 0
fi
sed -i '
/<value type="int" value="8"\/>/i\
        <value type="int" value="20"/>
/<property name="plugins" type="empty">/a\
    <property name="plugin-20" type="string" value="launcher">\
      <property name="items" type="array">\
        <value type="string" value="'"$launcher"'"/>\
      </property>\
    </property>
' "$panel"
