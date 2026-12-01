#!/bin/sh
# Runs as root in the Hetzner rescue system (Debian) of a new Cloud server. It turns the server's
# disk into its own unattended Windows installer: partition 1 is the future C:, partition 2 holds
# the ISO's files, the virtio drivers and the winlab scripts, and GRUB in the MBR chainloads the
# installer's bootmgr. new-windows-vm.ps1 calls the steps in order and swaps the ISOs between them.
#
#   rescue-prepare.sh disk <installer GiB>   partition, format and mount the installer partition
#   rescue-prepare.sh media                  copy the Windows ISO (attached now) and verify its WIMs
#   rescue-prepare.sh repair                 fix install.wim from the donor ISO (attached now)
#   rescue-prepare.sh drivers <dir>          copy the virtio drivers for <dir> (2k25, 2k22, w11 ...)
#   rescue-prepare.sh finish                 patch boot.wim, stage the payload, install GRUB, unmount
#
# Hetzner's ISO storage sometimes cannot read one MiB of the Server 2025 English ISO (any location,
# not every time; 2026-12-01). "media" then copies install.wim with the unreadable sectors zeroed and
# exits 4: the launcher attaches the German ISO of the same build and "repair" splices the damaged
# blobs from it (wimfix.py). Exit 3 means a failure that cannot be repaired that way.
set -eu
DISK=/dev/sda
INST=/mnt/inst
ISO=/mnt/iso
PAYLOAD=/root/payload

# mount_iso udf|any
mount_iso() {
    umount "$ISO" 2>/dev/null || true
    # After attach_iso swaps the medium the kernel keeps the old size until a rescan, and reads past
    # it fail with "LBA out of range".
    echo 1 > /sys/block/sr0/device/rescan
    sleep 2
    mkdir -p "$ISO"
    # Windows media must be UDF: install.wim is over 4 GiB, past ISO 9660's file size limit.
    # The virtio-win ISO has ISO 9660 only.
    if [ "$1" = udf ]; then
        mount -t udf -o ro /dev/sr0 "$ISO"
    else
        mount -t udf -o ro /dev/sr0 "$ISO" 2>/dev/null || mount -t iso9660 -o ro /dev/sr0 "$ISO"
    fi
}

case "$1" in
disk)
    gib=$2
    apt-get update -qq
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq wimtools ntfs-3g grub-pc-bin parted cpio python3 >/dev/null
    umount "$INST" 2>/dev/null || true
    wipefs -a "$DISK" >/dev/null
    parted -s -- "$DISK" mklabel msdos \
        mkpart primary ntfs 1MiB "-${gib}GiB" \
        mkpart primary ntfs "-${gib}GiB" 100% \
        set 1 boot on
    partprobe "$DISK"
    sleep 1
    mkntfs -Q -L INSTALL "${DISK}2" >/dev/null
    mkdir -p "$INST"
    mount -t ntfs-3g "${DISK}2" "$INST"
    ;;
media)
    mount_iso udf
    # Everything but install.wim with cp; any read error there is fatal.
    if ! (cd "$ISO" && find . -path ./sources/install.wim -prune -o -print | cpio -pdm --quiet "$INST"); then
        echo 'media: read errors outside install.wim'
        exit 3
    fi
    wimlib-imagex verify "$INST/sources/boot.wim" >/dev/null 2>&1 || { echo 'media: boot.wim does not verify'; exit 3; }
    python3 /root/wimfix.py copy "$ISO/sources/install.wim" "$INST/sources/install.wim" /root/bad.json
    umount "$ISO"
    if ! wimlib-imagex verify "$INST/sources/install.wim" >/dev/null 2>&1; then
        [ "$(cat /root/bad.json)" != '[]' ] || { echo 'media: install.wim does not verify'; exit 3; }
        echo 'media: install.wim needs a repair'
        exit 4
    fi
    wimlib-imagex info "$INST/sources/install.wim" | sed -n 's/^Name: *//p'
    ;;
repair)
    mount_iso udf
    python3 /root/wimfix.py repair "$INST/sources/install.wim" "$ISO/sources/install.wim" /root/bad.json || exit 3
    umount "$ISO"
    wimlib-imagex verify "$INST/sources/install.wim" >/dev/null 2>&1 || { echo 'repair: still does not verify'; exit 3; }
    echo 'repair: install.wim verifies'
    ;;
drivers)
    mount_iso any
    mkdir -p "$INST/virtio"
    for d in "$ISO"/*/"$2"/amd64; do
        n=$(basename "$(dirname "$(dirname "$d")")")
        mkdir -p "$INST/virtio/$n"
        cp -r "$d"/. "$INST/virtio/$n/"
    done
    cp "$ISO/virtio-win-guest-tools.exe" "$INST/virtio/"
    ls "$INST/virtio/vioscsi/vioscsi.inf" "$INST/virtio/NetKVM/netkvm.inf" >/dev/null
    umount "$ISO"
    ;;
finish)
    mkdir -p "$INST/winlab" /root/pe/drivers
    cp "$PAYLOAD"/autounattend.xml "$PAYLOAD"/pe.cmd "$PAYLOAD"/post.ps1 "$PAYLOAD"/SetupComplete.cmd \
        "$PAYLOAD"/administrators_authorized_keys "$INST/winlab/"
    # WinPE gets the storage and network drivers inside boot.wim (X:\winlab), since it cannot see
    # the disk before vioscsi is loaded, and winpeshl.ini runs pe.cmd instead of the Setup GUI.
    for d in vioscsi viostor NetKVM; do cp -r "$INST/virtio/$d" /root/pe/drivers/; done
    cp "$PAYLOAD/pe.cmd" /root/pe/
    printf 'add /root/pe /winlab\nadd %s /Windows/System32/winpeshl.ini\n' "$PAYLOAD/winpeshl.ini" \
        | wimlib-imagex update "$INST/sources/boot.wim" 2 >/dev/null
    grub-install --target=i386-pc --boot-directory="$INST" "$DISK" 2>&1 | tail -1
    # Windows on partition 1 boots its own bootmgr; until then, the installer's bootmgr. Setup's
    # bootsect /mbr in pe.cmd replaces GRUB anyway.
    cat > "$INST/grub/grub.cfg" <<'EOF'
set timeout=1
insmod part_msdos
insmod ntfs
insmod ntldr
if search --no-floppy --file --set=root /Windows/System32/winload.exe; then
  ntldr /bootmgr
else
  search --no-floppy --file --set=root /winlab/pe.cmd
  ntldr /bootmgr
fi
boot
EOF
    sync
    umount "$INST"
    ;;
*)
    echo "unknown step $1" >&2
    exit 2
    ;;
esac
