#!/bin/sh
# Runs in the Hetzner rescue system (Debian). Writes the official FreeBSD VM image to the disk and
# puts a NoCloud seed (FAT, label CIDATA) with /root/seed/meta-data and /root/seed/user-data into
# the image's own empty 1 MiB "config-drive" partition, so root stays the last partition and growfs
# can grow it on the first boot.
#
#   sh rescue-write.sh <base url> <image file name>
# Exit 3: the download does not match CHECKSUM.SHA256.
set -eu
BASE=$1
IMG=$2
DISK=${DISK:-/dev/sda}
cd /root

need() { command -v "$1" >/dev/null 2>&1 || { apt-get -qq update && DEBIAN_FRONTEND=noninteractive apt-get -qq install -y "$2" >/dev/null; }; }
need sgdisk gdisk
need mkfs.vfat dosfstools
need xz xz-utils
need curl curl

lsblk -dno NAME,SIZE,MODEL "$DISK"
curl -fsS -o CHECKSUM.SHA256 "$BASE/CHECKSUM.SHA256"
t0=$(date +%s)
curl -fsS --retry 3 -o "$IMG" "$BASE/$IMG"
want=$(sed -n "s/^SHA256 ($IMG) = \([0-9a-f]*\)\$/\1/p" CHECKSUM.SHA256)
have=$(sha256sum "$IMG" | cut -d' ' -f1)
if [ -z "$want" ] || [ "$want" != "$have" ]; then
    echo "checksum mismatch: got $have, CHECKSUM.SHA256 says '$want'"
    exit 3
fi
echo "downloaded $(stat -c %s "$IMG") bytes in $(( $(date +%s) - t0 )) s, sha256 ok"

xz -dc "$IMG" | dd of="$DISK" bs=4M conv=fsync status=none
rm -f "$IMG"
sync
# The image ends at 5 GiB: move the backup GPT to the end of the disk.
sgdisk -e "$DISK" >/dev/null
partprobe "$DISK" 2>/dev/null || blockdev --rereadpt "$DISK"
udevadm settle 2>/dev/null || sleep 2
sgdisk -p "$DISK" | sed -n '/^Number/,$p'

n=$(sgdisk -p "$DISK" | awk '$NF == "config-drive" { print $1 }')
[ -n "$n" ] || { echo "no config-drive partition in the image"; exit 1; }
part="$DISK$n"
[ -b "$part" ] || { echo "no block device $part"; exit 1; }
mkfs.vfat -n CIDATA "$part" >/dev/null
mkdir -p /mnt/seed
mount -t vfat "$part" /mnt/seed
cp /root/seed/meta-data /root/seed/user-data /mnt/seed/
ls -l /mnt/seed
umount /mnt/seed
blkid "$part"
sync
echo "image and seed written"
