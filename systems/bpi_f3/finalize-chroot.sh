#!/bin/bash
: "${LOOP_DEVICE:?imagebuilder must supply its allocated loop device}"

# write the special boot header at the beginning of the disk back as
# it seems to get overwritten when creating the partitions with fdisk
dd if=/boot/extra/boot-bpi-f3-armbian.dd of="$LOOP_DEVICE" bs=1 count=68
