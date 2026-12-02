#!/bin/sh
# Install the reviewed MT8186 SOF UCM profile (see
# /usr/share/tillyos/ucm2/PROVENANCE) until Debian's alsa-ucm-conf ships it.
# Without it the AFE routes stay off and sound servers probe raw PCMs.
set -eu
profile=MediaTek/mt8186-sof/mt6366-rt1019-rt5682s
ucm=/target/usr/share/alsa/ucm2
mkdir -p "$ucm/$profile" "$ucm/conf.d/sof-mt8186_rt10"
cp /usr/share/tillyos/ucm2/$profile/*.conf "$ucm/$profile/"
ln -sfn "../../$profile/sof-mt8186-mt6366-rt1019-rt5682s.conf" \
    "$ucm/conf.d/sof-mt8186_rt10/sof-mt8186_rt1019_rt5682s.conf"
