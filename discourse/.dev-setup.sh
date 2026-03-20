#!/usr/bin/env bash
set -e

export PGDATA="$PWD/.pgdata"
export PGHOST="$PWD/.pgdata"
export REDIS_DIR="$PWD/.redis"

# Reinitialize PostgreSQL
rm -rf "$PGDATA"
initdb --no-locale --encoding=UTF8 -D "$PGDATA"
echo "unix_socket_directories = '$PGDATA'" >> "$PGDATA/postgresql.conf"
echo "listen_addresses = ''" >> "$PGDATA/postgresql.conf"

# Start PostgreSQL
pg_ctl -D "$PGDATA" -l "$PGDATA/postgres.log" start
sleep 1

# Start Redis
mkdir -p "$REDIS_DIR"
redis-server --daemonize yes --dir "$REDIS_DIR" --logfile "$REDIS_DIR/redis.log" --port 6379

# Create discourse user
createuser -h "$PGDATA" -s discourse 2>/dev/null || true

echo "=== Services running ==="
pg_isready -h "$PGDATA"
redis-cli ping

# Install deps
echo "=== Installing Ruby gems ==="
bundle install 2>&1 | tail -3

echo "=== Installing JS deps ==="
pnpm install 2>&1 | tail -3

echo "=== Creating database ==="
bundle exec rake db:create db:migrate 2>&1 | tail -5

echo "=== Creating admin user ==="
DISCOURSE_DEVELOPER_EMAILS="admin@example.com" bundle exec rake admin:create <<EOF
admin@example.com
password123456
password123456
Y
EOF

echo ""
echo "=== SETUP COMPLETE ==="
echo "Run: bin/ember-cli -u"
echo "Then visit: http://localhost:4200"
echo "Login: admin@example.com / password123456"
