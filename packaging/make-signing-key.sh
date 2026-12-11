#!/usr/bin/env bash
# Makes the key that releases are signed with.
#
#   packaging/make-signing-key.sh                make the key and add its public half to
#                                                packaging/release-signing.pub
#   packaging/make-signing-key.sh --set-secret   also store the secret half in the GitHub
#                                                repository, as RELEASE_SIGNING_KEY (uses gh)
#
# The secret half is written to ~/.config/publicus/release-signing.key, for
# you alone to read. Keep a copy somewhere safe (a password manager): without
# it no release can be signed that apps already in use will accept.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
key="${XDG_CONFIG_HOME:-$HOME/.config}/publicus/release-signing.key"
pub="$repo/packaging/release-signing.pub"

if [ -e "$key" ]; then
	echo "There is a key already: $key" >&2
	echo "Move it away first if you mean to make another." >&2
	exit 1
fi
if ! openssl genpkey -algorithm ed25519 -out /dev/null 2>/dev/null; then
	echo "This needs an openssl that knows Ed25519 (1.1.1 or newer)." >&2
	exit 1
fi

mkdir -p "$(dirname "$key")"
(umask 077 && openssl genpkey -algorithm ed25519 -out "$key")
{
	echo
	echo "# Added $(date -u +%Y-%m-%d)."
	openssl pkey -in "$key" -pubout
} >>"$pub"

echo "==> The secret half is in $key"
echo "    Keep a copy of that file somewhere safe."
echo "==> Its public half is added to packaging/release-signing.pub"
echo "    Commit that file: from the next release on, the app only takes signed updates."

if [ "${1:-}" = "--set-secret" ]; then
	gh secret set RELEASE_SIGNING_KEY --repo JustinElst/Publicus-Linux-Desktop-Theme <"$key"
	echo "==> Stored in the repository as the secret RELEASE_SIGNING_KEY"
else
	echo "==> Still to do: store it in the repository, for the release workflow to sign with:"
	echo "    gh secret set RELEASE_SIGNING_KEY --repo JustinElst/Publicus-Linux-Desktop-Theme < \"$key\""
fi
