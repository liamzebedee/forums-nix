#!/usr/bin/env bash
set -euo pipefail

export PGDATA="$PWD/.pgdata"
export PGHOST="$PWD/.pgdata"

# Ensure PG running
pg_ctl -D "$PGDATA" -l "$PGDATA/postgres.log" start 2>/dev/null || true
redis-cli ping >/dev/null 2>&1 || redis-server --daemonize yes --dir "$PWD/.redis" --logfile "$PWD/.redis/redis.log" --port 6379

# Use rails console to create admin directly
bundle exec rails runner "
u = User.new(
  email: 'admin@example.com',
  username: 'admin',
  name: 'Admin',
  active: true,
  approved: true,
  admin: true
)
u.password = 'supersecretpassword123'
u.save!
u.email_tokens.update_all(confirmed: true)
u.activate
puts 'Admin created: admin@example.com / supersecretpassword123'
"
