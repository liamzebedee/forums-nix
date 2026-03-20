#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

ADMIN_USER="${1:-admin}"
PORT="${2:-8070}"

if [ ! -d anarki ]; then
  echo "Cloning anarki..."
  git clone https://github.com/arclanguage/anarki.git
  raco pkg install --auto sha
fi

mkdir -p anarki/apps/news/www
echo "$ADMIN_USER" > anarki/apps/news/www/admins

# Generate a blocking arc script (nsv without thread keeps process alive)
cat > anarki/apps/news/run-news-local.arc <<EOF
(require "apps/news/news.arc")
(nsv $PORT)
EOF

echo "Starting News on http://localhost:$PORT (admin: $ADMIN_USER)"
cd anarki/apps/news
racket -t ../../boot.rkt -e '(anarki-init-in-main-namespace-verbose) (aload-with-main-settings "run-news-local.arc")'
