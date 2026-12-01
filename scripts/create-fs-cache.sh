#!/bin/bash

cd `dirname $0`/..
export WORKDIR=`pwd`

if [ "$#" != "2" ]; then
  echo "Usage: $0 aarch64 trixie" >&2
  exit 1
fi

. scripts/target-functions.sh
ib_check_arch_release "$1" "$2" || exit 1

. "$WORKDIR/scripts/build-runtime.sh"
ib_require_vm
export BUILD_ROOT_CACHE=${BUILD_ROOT_CACHE:-$IB_BASE/imagebuilder-${1}-${2}-cache}
ib_check_path "$BUILD_ROOT_CACHE"

if [ -f ${WORKDIR}/scripts/imagebuilder.conf ]; then
  . ${WORKDIR}/scripts/imagebuilder.conf
fi

if [ ! -d ${BUILD_ROOT_CACHE} ]; then
  echo ""
  echo "root fs cache for ${1} ${2} does not exist, so creating one"
  echo ""
  mkdir -p ${BUILD_ROOT_CACHE}
  cd ${BUILD_ROOT_CACHE}

  BOOTSTRAP_ARCH=arm64
  mkdir -p ${BUILD_ROOT_CACHE}/etc/apt
  LANG=C debootstrap --variant=minbase --arch=${BOOTSTRAP_ARCH} ${2} ${BUILD_ROOT_CACHE} http://deb.debian.org/debian/
  # exit if debootstrap failed for some reason
  if [ "$?" != "0" ]; then
    echo ""
    echo "error while running debootstrap - giving up"
    echo ""
    rm -rf ${BUILD_ROOT_CACHE}
    exit 1
  fi
  cp ${WORKDIR}/files/trixie-${BOOTSTRAP_ARCH}-sources.list ${BUILD_ROOT_CACHE}/etc/apt/sources.list
  # parse in the proper debian version
  sed -i "s,DEBIANVERSION,trixie,g" ${BUILD_ROOT_CACHE}/etc/apt/sources.list

  cp ${WORKDIR}/scripts/create-chroot-stage-01.sh ${BUILD_ROOT_CACHE}

  # in case of a leftover debootstrap dir move it out of the way to /tmp
  # this way the logs are still around and it will be cleaned on first boot
  if [ -d ${BUILD_ROOT_CACHE}/debootstrap ]; then
    mv ${BUILD_ROOT_CACHE}/debootstrap ${BUILD_ROOT_CACHE}/tmp
  fi

  mount -o bind /dev ${BUILD_ROOT_CACHE}/dev
  mount -o bind /dev/pts ${BUILD_ROOT_CACHE}/dev/pts
  mount -t sysfs /sys ${BUILD_ROOT_CACHE}/sys
  mount -t proc /proc ${BUILD_ROOT_CACHE}/proc
  if [ ! -L /etc/mtab ]; then
    cp /proc/mounts ${BUILD_ROOT_CACHE}/etc/mtab
  fi
  # this is to have some useable resolver values during image build - it will be overwritten later
  cp /etc/resolv.conf ${BUILD_ROOT_CACHE}/etc/resolv.conf

  printf "#!/bin/sh\nexit 101\n" > "${BUILD_ROOT_CACHE}/usr/sbin/policy-rc.d"
  chmod +x "${BUILD_ROOT_CACHE}/usr/sbin/policy-rc.d"
  ib_package_cache "$BUILD_ROOT_CACHE"
  chroot ${BUILD_ROOT_CACHE} /create-chroot-stage-01.sh ${2} ${1}
  rm "${BUILD_ROOT_CACHE}/usr/sbin/policy-rc.d"

  umount ${BUILD_ROOT_CACHE}/proc ${BUILD_ROOT_CACHE}/sys ${BUILD_ROOT_CACHE}/dev/pts ${BUILD_ROOT_CACHE}/dev
  touch "${BUILD_ROOT_CACHE}/.imagebuilder-complete"
else
  test -f "${BUILD_ROOT_CACHE}/.imagebuilder-complete"
  echo ""
  echo "root fs cache for ${1} ${2} exists - please delete ${BUILD_ROOT_CACHE} to create a fresh one"
  echo ""
fi
