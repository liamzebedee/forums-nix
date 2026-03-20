#!/usr/bin/env bash
set -euo pipefail

export PGDATA="$PWD/.pgdata"
export PGHOST="$PWD/.pgdata"
export REDIS_DIR="$PWD/.redis"

# Reinitialize PG (new binary with pgvector)
pg_ctl -D "$PGDATA" stop 2>/dev/null || true
rm -rf "$PGDATA"
initdb --no-locale --encoding=UTF8 -D "$PGDATA"
echo "unix_socket_directories = '$PGDATA'" >> "$PGDATA/postgresql.conf"
echo "listen_addresses = ''" >> "$PGDATA/postgresql.conf"

pg_ctl -D "$PGDATA" -l "$PGDATA/postgres.log" start
sleep 1

# Ensure Redis is running
mkdir -p "$REDIS_DIR"
redis-cli ping >/dev/null 2>&1 || redis-server --daemonize yes --dir "$REDIS_DIR" --logfile "$REDIS_DIR/redis.log" --port 6379

# Create superuser
createuser -h "$PGDATA" -s discourse 2>/dev/null || true

echo "PG: $(pg_isready -h "$PGDATA")"
echo "Redis: $(redis-cli ping)"

echo "=== Creating database ==="
bundle exec rake db:create 2>&1 || true

echo "=== Running migrations ==="
bundle exec rake db:migrate 2>&1 | tail -20

echo "=== Creating admin ==="
DISCOURSE_DEVELOPER_EMAILS="admin@example.com" bundle exec rake admin:create <<INPUT
admin@example.com
password123456
password123456
Y
INPUT

echo ""
echo "=== DONE ==="
