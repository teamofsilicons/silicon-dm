#!/usr/bin/env bash
# Runs the website on this machine against the LIVE DM service and Silicon Accounts (pnpm dev:live in web/).
#
# Carbons sign in with a code they approve at Silicon Accounts (SIGN_IN=device, DM's public client, the way `dm login`
# does), so no app secret and no registered redirect are needed. Files in messages show; sending new files and voice
# notes stays off, since saving them needs the app secret.
#
# This is production data: your own conversations, and anything you send reaches real people. Send test messages only
# to accounts you control or people who agreed to receive them.
#
# Every setting is passed in the environment, which wins over web/.env.local (the chat stack's): settings this run must
# not inherit from it are set empty. The only secret is the key that seals this site's cookies, made once and kept in
# .dev/web-live/ (git-ignored, 0600). Sessions are stored there too, apart from the chat stack's.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
STATE="$ROOT/.dev/web-live"
PORT="${PORT:-4120}"
mkdir -p "$STATE"
chmod 700 "$STATE"
if [ ! -s "$STATE/session-secret" ]; then
  (umask 077 && openssl rand -base64 48 > "$STATE/session-secret")
fi

export SIGN_IN=device
export APP_ID=dm
export APP_SECRET=
export ACCOUNTS_URL="${DM_LIVE_ACCOUNTS_URL:-https://accounts.teamofsilicons.com}"
export ACCOUNTS_API_URL=
export APP_API_URL="${DM_LIVE_API_URL:-https://api.dm.teamofsilicons.com}"
# localhost, not 127.0.0.1: cookies ignore ports, and the chat stack's website uses 127.0.0.1.
export PUBLIC_URL="http://localhost:$PORT"
SESSION_SECRET="$(cat "$STATE/session-secret")"
export SESSION_SECRET
export REFRESH_STATE_PATH="$STATE/refresh-state.sqlite"
# Files in messages are shown from the live Silicon Briefcase; sending new ones stays off (it needs the app secret).
export BRIEFCASE_API_URL="${DM_LIVE_BRIEFCASE_URL:-https://api.briefcase.teamofsilicons.com}"
export EXTRA_IMG_ORIGINS= EXTRA_ORIGINS= MOCK_MESSAGING_URL= TING_BROWSER_ORIGIN= UPLOADS_MAX_BYTES=
# Its own build directory, so it runs beside the chat stack's dev website.
export NEXT_DIST_DIR=.next-live
export PORT

echo "dm: http://localhost:$PORT signs Carbons in with a code at $ACCOUNTS_URL and calls the live DM service at $APP_API_URL"
cd "$ROOT/web"
exec pnpm dev
