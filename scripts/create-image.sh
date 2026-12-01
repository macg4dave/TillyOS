#!/bin/bash

cd `dirname $0`/..
export WORKDIR=`pwd`

. scripts/args-and-arch-check-functions.sh
. scripts/build-runtime.sh
. scripts/chromebook-functions.sh
ib_require_vm
test "$(cat "$BUILD_ROOT/.imagebuilder-target")" = "$1 $2 $3"

# get the imagebuilder config
if [ -f scripts/imagebuilder.conf ]; then
  . scripts/imagebuilder.conf
fi

if [ ! -d ${BUILD_ROOT} ]; then
  echo ""
  echo "build root dir ${BUILD_ROOT} does not exists - please run create-fs.sh first ..."
  echo ""
  exit 1
fi

if [ ! -d ${DOWNLOAD_DIR} ]; then
  echo ""
  echo "download dir ${DOWNLOAD_DIR} does not exists - please run get-files.sh first ..."
  echo ""
  exit 1
fi

# check that everything is there and set
if [ ! -x /usr/bin/unlz4 ]; then
  echo ""
  echo "unlz4 not found - please install the lz4 package - giving up"
  echo ""
  exit 1
fi
if [ ! -f systems/${1}/mbr-partitions.txt ] && [ ! -f systems/${1}/gpt-partitions.txt ]; then
  echo ""
  echo "systems/${1}/mbr-partitions.txt or systems/${1}/gpt-partitions.txt does not exist - giving up"
  echo ""
  exit 1
fi
if [ ! -f systems/${1}/partition-mapping.txt ]; then
  echo ""
  echo "systems/${1}/partition-mapping.txt does not exist - giving up"
  echo ""
  exit 1
else
  # get partition mapping info
  . systems/${1}/partition-mapping.txt
  # check that all required variables are set
  if [ "$BOOTFS" != "" ]; then
    echo "BOOTFS=$BOOTFS"
  else
    echo ""
    echo "BOOTFS is not set in systems/${1}/partition-mapping.txt - giving up"
    echo ""
    exit 1
  fi
  if [ "$ROOTFS" != "" ]; then
    echo "ROOTFS=$ROOTFS"
  else
    echo ""
    echo "ROOTFS is not set in systems/${1}/partition-mapping.txt - giving up"
    echo ""
    exit 1
  fi
  if [ "$ROOTFS" = "btrfs" ]; then
    if [ ! -x /bin/mkfs.btrfs ] && [ ! -x /usr/sbin/mkfs.btrfs ] && [ ! -x /sbin/mkfs.btrfs ] ; then
      echo ""
      echo "mkfs.btrfs is not available - please install the btrfs-progs package"
      echo ""
      exit 1
    fi
  fi
  if [ "$BOOTPART" != "" ]; then
    echo "BOOTPART=$BOOTPART"
  else
    echo ""
    echo "BOOTPART is not set in systems/${1}/partition-mapping.txt - giving up"
    echo ""
    exit 1
  fi
  if [ "$ROOTPART" != "" ]; then
    echo "ROOTPART=$ROOTPART"
  else
    echo ""
    echo "ROOTPART is not set in systems/${1}/partition-mapping.txt - giving up"
    echo ""
    exit 1
  fi
  if [ "$SWAPPART" != "" ]; then
    echo "SWAPPART=$SWAPPART"
  else
    echo ""
    echo "INFO: SWAPPART is not set in systems/${1}/partition-mapping.txt - this is ok"
    echo ""
  fi
  if [ "$IMAGESIZE" != "" ]; then
    echo "IMAGESIZE=$IMAGESIZE"
  fi
fi

mkdir -p ${IMAGE_DIR}
if [ -d  ${MOUNT_POINT} ]; then
  echo ""
  echo "mount point ${MOUNT_POINT} already exists - giving up for safety reasons ..."
  echo ""
  exit 1
fi

mkdir -p ${MOUNT_POINT}

if [ -f ${IMAGE_DIR}/${1}-${2}-${3}.img ]; then
  echo ""
  echo "image file ${IMAGE_DIR}/${1}-${2}-${3}.img already exists - giving up for safety reasons ..."
  echo ""
  exit 1
fi

# we use less than the marketing capacity of the sd card as it is usually lower in reality 3.8/5.8gb
# the compressed btrfs root needs less space on disk
if [ "$IMAGESIZE" != "" ]; then
    truncate -s ${IMAGESIZE} ${IMAGE_DIR}/${1}-${2}-${3}.img
else
  if [ "$ROOTFS" = "btrfs" ]; then
    truncate -s 3892M ${IMAGE_DIR}/${1}-${2}-${3}.img
  else
    truncate -s 5940M ${IMAGE_DIR}/${1}-${2}-${3}.img
  fi
fi

ib_attach "${IMAGE_DIR}/${1}-${2}-${3}.img"

# Magneton's complete layout is verified under the whole-device lock.
exec 8<>"$LOOP_DEVICE"
flock -n 8
ib_corsola_layout "$LOOP_DEVICE"
BOOTPARTLABEL="bootpart"
ROOTPARTLABEL="rootpart"

if [ "$BOOTFS" = "fat" ]; then
  mkfs.vfat -F32 -n BOOTPART ${LOOP_DEVICE}p$BOOTPART
elif [ "$BOOTFS" = "ext2" ]; then
  mkfs -t ext2 -m 0 -L $BOOTPARTLABEL ${LOOP_DEVICE}p$BOOTPART
elif [ "$BOOTFS" = "ext4" ]; then
  mkfs -t ext4 -O ^has_journal -m 0 -L $BOOTPARTLABEL ${LOOP_DEVICE}p$BOOTPART
fi

if [ "$ROOTFS" = "btrfs" ]; then
  mkfs -t btrfs -m single -L $ROOTPARTLABEL ${LOOP_DEVICE}p$ROOTPART
  mount -o ssd,compress-force=zstd,noatime,nodiratime ${LOOP_DEVICE}p$ROOTPART ${MOUNT_POINT}
else
  mkfs -t ext4 -O ^has_journal -m 2 -L $ROOTPARTLABEL ${LOOP_DEVICE}p$ROOTPART
  mount ${LOOP_DEVICE}p$ROOTPART ${MOUNT_POINT}
fi
mkdir ${MOUNT_POINT}/boot
mount ${LOOP_DEVICE}p$BOOTPART ${MOUNT_POINT}/boot

echo "copying over the root fs to the target image - this may take a while ..."
date
rsync -axADHSX --no-inc-recursive ${BUILD_ROOT}/ ${MOUNT_POINT}
date
echo "done"

if [ "$SWAPPART" != "" ]; then
  mkswap -L swappart ${LOOP_DEVICE}p$SWAPPART
else
  if [ "$ROOTFS" = "btrfs" ]; then
    btrfs subvolume create ${MOUNT_POINT}/swap
    chmod 755 ${MOUNT_POINT}/swap
    chattr -R +C ${MOUNT_POINT}/swap
  else
    mkdir ${MOUNT_POINT}/swap
  fi
  truncate -s 0 ${MOUNT_POINT}/swap/file.0
  fallocate -l 512M ${MOUNT_POINT}/swap/file.0
  chmod 600 ${MOUNT_POINT}/swap/file.0
  mkswap -L swapfile.0 ${MOUNT_POINT}/swap/file.0
  sed -i 's,LABEL=swappart,/swap/file.0,g' ${MOUNT_POINT}/etc/fstab
fi

# create a customized fstab file
cp /dev/null ${MOUNT_POINT}/etc/fstab
# the pmos initramfs is premounting /boot already, so no need to mount it via fstab
if [ "$PMOSKERNEL" = "true" ]; then
  FSTAB_EXT4_BOOT="LABEL=$BOOTPARTLABEL /boot ext4 defaults,noatime,nodiratime,errors=remount-ro,noauto 0 2"
  FSTAB_EXT2_BOOT="LABEL=$BOOTPARTLABEL /boot ext2 defaults,noatime,nodiratime,errors=remount-ro,noauto 0 2"
else
  FSTAB_EXT4_BOOT="LABEL=$BOOTPARTLABEL /boot ext4 defaults,noatime,nodiratime,errors=remount-ro 0 2"
  FSTAB_EXT2_BOOT="LABEL=$BOOTPARTLABEL /boot ext2 defaults,noatime,nodiratime,errors=remount-ro 0 2"
fi
# pmos kernels do not use fat boot partitions, so the name can be hardcoded here
FSTAB_VFAT_BOOT="LABEL=BOOTPART /boot vfat defaults,rw,flush,umask=000 0 0"
FSTAB_BTRFS_ROOT="LABEL=$ROOTPARTLABEL / btrfs defaults,ssd,compress-force=zstd,noatime,nodiratime 0 1"
FSTAB_EXT4_ROOT="LABEL=$ROOTPARTLABEL / ext4 defaults,noatime,nodiratime,errors=remount-ro 0 1"
FSTAB_SWAP_FILE="/swap/file.0 none swap sw 0 0"
FSTAB_SWAP_PART="LABEL=swappart none swap sw 0 0"

if [ "$BOOTFS" = "ext4" ]; then
  echo $FSTAB_EXT4_BOOT >> ${MOUNT_POINT}/etc/fstab
elif [ "$BOOTFS" = "ext2" ]; then
  echo $FSTAB_EXT2_BOOT >> ${MOUNT_POINT}/etc/fstab
else
  echo $FSTAB_VFAT_BOOT >> ${MOUNT_POINT}/etc/fstab
fi
if [ "$ROOTFS" = "btrfs" ]; then
  echo $FSTAB_BTRFS_ROOT >> ${MOUNT_POINT}/etc/fstab
else
  echo $FSTAB_EXT4_ROOT >> ${MOUNT_POINT}/etc/fstab
fi
if [ "$SWAPPART" = "" ]; then
  echo $FSTAB_SWAP_FILE >> ${MOUNT_POINT}/etc/fstab
else
  echo $FSTAB_SWAP_PART >> ${MOUNT_POINT}/etc/fstab
fi

# prepare for a complete chroot env partially needed by the following steps
mount -o bind /dev ${MOUNT_POINT}/dev
mount -o bind /dev/pts ${MOUNT_POINT}/dev/pts
mount -o bind /run ${MOUNT_POINT}/run
mount -t sysfs /sys ${MOUNT_POINT}/sys
mount -t proc /proc ${MOUNT_POINT}/proc

# do this to avoid failing apt installs due to a too old fs-cache
ib_package_cache "$MOUNT_POINT"
chroot ${MOUNT_POINT} apt-get update

# preparation and installation of the kernel + initrd via velvet-tools on aarch64 chromebooks
if ([ "${CROSPARTS_LEGACY}" = "true" ] || [ "${CROSPARTS}" = "true" ]) && [ "$(cat ${DOWNLOAD_DIR}/arch.txt)" = "aarch64" ]; then
  export NO_FLASH=1
  if [ "$1" = chromebook_corsola ]; then
    . systems/chromebook_corsola/packages.lock
    chroot "$MOUNT_POINT" apt-get -y install "velvet-tools=$VELVET_TOOLS_VERSION"
  else
    chroot "$MOUNT_POINT" apt-get -y install velvet-tools
  fi
  test "$(losetup -n -O BACK-FILE "$LOOP_DEVICE")" = "${IMAGE_DIR}/${1}-${2}-${3}.img"
  ib_chromebook_kernel "$MOUNT_POINT" "$LOOP_DEVICE" "$ROOTPART"
  # Unique identifiers avoid collisions when recovery media is also attached.
  boot_uuid=$(blkid -s UUID -o value "${LOOP_DEVICE}p${BOOTPART}")
  fs_uuid=$(blkid -s UUID -o value "${LOOP_DEVICE}p${ROOTPART}")
  sed -i "s/LABEL=$BOOTPARTLABEL/UUID=$boot_uuid/; s/LABEL=$ROOTPARTLABEL/UUID=$fs_uuid/" "${MOUNT_POINT}/etc/fstab"
fi

# finalize script which is run chrooted per system
if [ -f ${WORKDIR}/systems/${1}/finalize-chroot.sh ]; then
  cp ${WORKDIR}/systems/${1}/finalize-chroot.sh ${MOUNT_POINT}/finalize-chroot.sh
  chmod a+x ${MOUNT_POINT}/finalize-chroot.sh
  chroot ${MOUNT_POINT} /finalize-chroot.sh ${1} ${2} ${3}
  rm -f ${MOUNT_POINT}/finalize-chroot.sh
fi

# create a useable default /etc/resolv.conf instead of the one from the build system
# it will usually be overwritten with something more useful via dhcp etc.
echo "nameserver 1.1.1.1" > ${MOUNT_POINT}/etc/resolv.conf

# umount all the extra stuff mounted for chroot usage as we are done with chroots now
if [ -n "${IB_APT_CACHE:-}" ]; then umount "${MOUNT_POINT}/var/cache/apt/archives"; fi
umount ${MOUNT_POINT}/proc ${MOUNT_POINT}/sys ${MOUNT_POINT}/run ${MOUNT_POINT}/dev/pts ${MOUNT_POINT}/dev

df -h ${MOUNT_POINT} ${MOUNT_POINT}/boot
umount ${MOUNT_POINT}/boot
umount ${MOUNT_POINT}

ib_detach

rmdir ${MOUNT_POINT}

echo ""
echo "the image is now ready at ${IMAGE_DIR}/${1}-${2}-${3}.img"
echo ""
