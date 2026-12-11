#!/usr/bin/env bash
# Signs the AppImages in dist/ for a release. For each one it writes
#   <name>.AppImage.sha256      its SHA-256 and name, as sha256sum prints them
#   <name>.AppImage.sha256.sig  the Ed25519 signature of that file
# and checks the signature against packaging/release-signing.pub, the keys
# the app is built with. The secret key comes in $RELEASE_SIGNING_KEY.
#
# With no key in release-signing.pub there is nothing to sign, and that is
# fine. With a key there and no secret it fails: the release would be one
# that the app refuses to update to.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
pub="$repo/packaging/release-signing.pub"
cd "$repo/dist"

if ! grep -q 'BEGIN PUBLIC KEY' "$pub"; then
	echo "==> No signing key in packaging/release-signing.pub: the release is not signed"
	exit 0
fi
if [ -z "${RELEASE_SIGNING_KEY:-}" ]; then
	echo "packaging/release-signing.pub holds a key, but the secret RELEASE_SIGNING_KEY is not set." >&2
	exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
(umask 077 && printf '%s\n' "$RELEASE_SIGNING_KEY" >"$work/key.pem")
# One file per public key.
awk -v dir="$work" '/BEGIN PUBLIC KEY/ {n++} n && !/^#/ && NF {print > (dir "/pub" n ".pem")}' "$pub"

for image in *.AppImage; do
	sha256sum "$image" >"$image.sha256"
	openssl pkeyutl -sign -inkey "$work/key.pem" -rawin -in "$image.sha256" -out "$image.sha256.sig"
	known=no
	for key in "$work"/pub*.pem; do
		if openssl pkeyutl -verify -pubin -inkey "$key" -rawin -in "$image.sha256" -sigfile "$image.sha256.sig" >/dev/null 2>&1; then
			known=yes
		fi
	done
	if [ "$known" != yes ]; then
		echo "The signature of $image does not match a key in packaging/release-signing.pub." >&2
		exit 1
	fi
	echo "==> Signed $image"
done
