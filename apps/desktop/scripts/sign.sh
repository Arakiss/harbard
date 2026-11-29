#!/usr/bin/env bash
# Sign a harbard.app bundle the same way every build, so macOS keeps the
# permissions given to the app (files on an external volume, the Documents
# folder) across updates.
#
#   apps/desktop/scripts/sign.sh <bundle>     how it signed, on stderr
#
# The identity is HARBARD_CODESIGN_IDENTITY, else the first line of
# {harbard home}/codesign-identity: the one scripts/install-cli.sh signs the
# CLI with. An ad-hoc signature is a new identity for each build, so macOS
# asks again after every update, and until someone answers, each read the
# app makes under that permission waits (2026-11-29: every workspace view
# hung on a checkout's .git/config on an external volume). Without an
# identity, or when it fails to sign, the bundle is signed ad hoc and the
# script says so.
set -euo pipefail
BUNDLE="${1:?usage: apps/desktop/scripts/sign.sh <bundle>}"
say() { echo "harbard sign — $*" >&2; }

IDENTITY="${HARBARD_CODESIGN_IDENTITY:-}"
ID_FILE="${HARBARD_HOME:-$HOME/.harbard}/codesign-identity"
if [[ -z "$IDENTITY" && -r "$ID_FILE" ]]; then
  IDENTITY="$(head -n 1 "$ID_FILE" | tr -d '\r')"
fi
if [[ -n "$IDENTITY" ]] && codesign --force --deep --sign "$IDENTITY" "$BUNDLE" 2>/dev/null; then
  say "signed: $IDENTITY (stable across builds)"
else
  if [[ -n "$IDENTITY" ]]; then say "warning: identity \"$IDENTITY\" did not sign; signing ad hoc"; fi
  codesign --force --deep --sign - "$BUNDLE" >&2
  say "signed: ad hoc (macOS asks again for this build's permissions)"
fi
