#!/bin/bash
# Signs a built Rookparcel.app with a Developer ID, puts it in a disk image, and has Apple
# notarize the image. Runs on a developer's Mac, never in CI: the keys stay off the runners.
#
#   packaging/macos/notarize.sh sign   <Rookparcel.app> <out.dmg>
#   packaging/macos/notarize.sh submit <out.dmg>      # exit 1 unless Apple accepts it
#
# sign needs DEVID_DIR: a private folder with private.pem, developerID_application.cer and
# DeveloperIDG2CA.cer. submit needs NOTARY_KEY (the .p8 file), NOTARY_KEY_ID, NOTARY_ISSUER.
#
# The hardened runtime blocks Apple Events, which Auto Shutdown sends (crates/cocoa
# src/mac/power.rs), unless the app has the entitlement in Rookparcel.entitlements.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"

sign() {
  local src="$1" dmg="$2" kc pass id
  : "${DEVID_DIR:?}"
  work="$(mktemp -d)"
  chmod 700 "$work"
  kc="$work/sign.keychain-db"
  # create-keychain may add itself to the user's search list: put the list back afterwards
  saved=()
  while IFS= read -r line; do saved+=("$line"); done \
    < <(security list-keychains -d user | sed -E 's/^ *"(.*)"$/\1/')
  cleanup() {
    security list-keychains -d user -s "${saved[@]}"
    security delete-keychain "$work/sign.keychain-db" 2>/dev/null || true
    rm -rf "$work"
  }
  trap cleanup EXIT
  pass="$(openssl rand -hex 24)"
  security create-keychain -p "$pass" "$kc"
  security set-keychain-settings -t 1800 "$kc"
  security unlock-keychain -p "$pass" "$kc"
  security import "$DEVID_DIR/DeveloperIDG2CA.cer" -k "$kc" >/dev/null
  security import "$DEVID_DIR/developerID_application.cer" -k "$kc" >/dev/null
  security import "$DEVID_DIR/private.pem" -k "$kc" -T /usr/bin/codesign >/dev/null
  security set-key-partition-list -S apple-tool:,apple: -s -k "$pass" "$kc" >/dev/null
  # codesign builds the certificate chain from the search list
  security list-keychains -d user -s "$kc" "${saved[@]}"
  id="$(openssl x509 -inform DER -in "$DEVID_DIR/developerID_application.cer" -noout \
    -fingerprint -sha1 | sed 's/.*=//; s/://g')"

  mkdir "$work/dmg"
  ditto "$src" "$work/dmg/Rookparcel.app"
  xattr -cr "$work/dmg/Rookparcel.app"
  codesign --force --keychain "$kc" --sign "$id" --options runtime --timestamp \
    --entitlements "$here/Rookparcel.entitlements" "$work/dmg/Rookparcel.app"
  codesign --verify --deep --strict --verbose=2 "$work/dmg/Rookparcel.app"
  ln -s /Applications "$work/dmg/Applications"
  # no "How to open Rookparcel.html": a notarized app opens without the workaround
  cp "$root/LICENSE.md" "$root/THIRD-PARTY-NOTICES.md" "$work/dmg/"
  hdiutil create -volname Rookparcel -srcfolder "$work/dmg" -ov -format UDZO "$dmg"
  codesign --force --keychain "$kc" --sign "$id" --timestamp "$dmg"
  codesign --verify --strict --verbose=2 "$dmg"
  hdiutil verify -quiet "$dmg"
  shasum -a 256 "$dmg"
}

submit() {
  local dmg="$1" out id status
  local auth=(--key "${NOTARY_KEY:?}" --key-id "${NOTARY_KEY_ID:?}" --issuer "${NOTARY_ISSUER:?}")
  out="$(xcrun notarytool submit "$dmg" "${auth[@]}" --wait --timeout 60m --output-format json)" || true
  echo "$out"
  id="$(plutil -extract id raw -o - - <<<"$out")"
  status="$(plutil -extract status raw -o - - <<<"$out")" || status=unknown
  if [ "$status" != Accepted ]; then
    xcrun notarytool log "$id" "${auth[@]}" || true
    echo "not notarized: $status (submission $id)" >&2
    exit 1
  fi
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
  # stapling changes the file: publish this checksum, not the one from sign
  shasum -a 256 "$dmg"
}

case "${1:-}" in
  sign) [ $# = 3 ] || { sed -n 2,11p "$0"; exit 2; }; sign "$2" "$3" ;;
  submit) [ $# = 2 ] || { sed -n 2,11p "$0"; exit 2; }; submit "$2" ;;
  *) sed -n 2,11p "$0"; exit 2 ;;
esac
