#!/bin/bash

cd `dirname $0`/..
export WORKDIR=`pwd`

. scripts/args-and-arch-check-functions.sh
. scripts/build-runtime.sh


if [ -d ${DOWNLOAD_DIR} ]; then
  echo ""
  echo "selected: ${1} - ${2} - ${3}"
  echo ""
  CURRENT_SYSTEM=$(cat ${DOWNLOAD_DIR}/system.txt)
  CURRENT_ARCH=$(cat ${DOWNLOAD_DIR}/arch.txt)
  CURRENT_RELEASE=$(cat ${DOWNLOAD_DIR}/release.txt)
  echo "existing download dir ${DOWNLOAD_DIR} is for: ${CURRENT_SYSTEM} - ${CURRENT_ARCH} - ${CURRENT_RELEASE}"
  echo ""
  if [ "${1}" = ${CURRENT_SYSTEM} ] && \
     [ "${2}" = ${CURRENT_ARCH} ] && \
     [ "${3}" = ${CURRENT_RELEASE} ]; then
    echo "both are matching!"
    echo "reusing the existing DOWNLOAD_DIR ${DOWNLOAD_DIR}"
    echo ""
    if [ "$1" = chromebook_corsola ]; then
      . systems/chromebook_corsola/get-files.sh
    fi
    exit 0
  else
    echo "both are not matching!"
    echo "please delete the DOWNLOAD_DIR ${DOWNLOAD_DIR} first to be able to create a new different one"
    echo ""
    exit 1
  fi
fi

# create downloads dir
mkdir -p ${DOWNLOAD_DIR}

# exit on errors
set -e

# note down selected system, arch and release in the download dir
echo ${1} > ${DOWNLOAD_DIR}/system.txt
echo ${2} > ${DOWNLOAD_DIR}/arch.txt
echo ${3} > ${DOWNLOAD_DIR}/release.txt

if [ -d "${OFFLINE_DIR}" ]; then
  echo 'Offline copying has no verified provenance; use the verified download cache.' >&2
  exit 1
fi
# The target guard above selects the pinned Magneton kernel source.
. systems/chromebook_corsola/get-files.sh

echo ""
echo "now run create-fs.sh ${1} ${2} ${3} to create the filesystem"
echo ""
