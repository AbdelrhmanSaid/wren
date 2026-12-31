#!/bin/bash
# Makes what releases are signed with, and hands it to GitHub Actions:
#
# - a key for updates: Wren installs nothing that is not signed with it
# - a certificate for the app: macOS knows Wren by it, so an update keeps its permissions
#
# Both stay in ~/.tauri/wren. Running this again uses the ones that are there.
set -euo pipefail
cd "$(dirname "$0")/.."

keys="$HOME/.tauri/wren"
mkdir -p "$keys"
chmod 700 "$keys"
umask 077

if [ ! -e "$keys/update.key" ]; then
  npx --yes @tauri-apps/cli signer generate --ci --password "" --write-keys "$keys/update.key" > /dev/null
fi

if [ ! -e "$keys/certificate.pem" ]; then
  # Apple's own openssl, so that it does not matter which others are installed.
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 7300 -subj "/CN=Wren" \
    -addext "basicConstraints=critical,CA:false" \
    -addext "keyUsage=critical,digitalSignature" \
    -addext "extendedKeyUsage=critical,codeSigning" \
    -keyout "$keys/key.part" -out "$keys/certificate.part" 2> /dev/null
  cat "$keys/key.part" "$keys/certificate.part" > "$keys/certificate.pem"
  rm "$keys/key.part" "$keys/certificate.part"
fi

sed -i '' "s|\"pubkey\": \".*\"|\"pubkey\": \"$(cat "$keys/update.key.pub")\"|" src-tauri/tauri.conf.json

gh secret set TAURI_SIGNING_PRIVATE_KEY < "$keys/update.key"
gh secret set SIGNING_CERTIFICATE < "$keys/certificate.pem"

echo "Done. Back up $keys: without it, no installed Wren can be updated again."
echo "Commit src-tauri/tauri.conf.json, which has the public key now."
