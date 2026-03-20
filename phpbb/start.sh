#!/usr/bin/env bash
set -euo pipefail

FORUM_DIR="$(cd "$(dirname "$0")" && pwd)"
DATA_DIR="$FORUM_DIR/.data"
MYSQL_DATADIR="$DATA_DIR/mysql"
MYSQL_SOCKET="$DATA_DIR/mysql.sock"
MYSQL_PID="$DATA_DIR/mysql.pid"
NGINX_DIR="$DATA_DIR/nginx"
PHP_FPM_SOCKET="$DATA_DIR/php-fpm.sock"
PHP_FPM_PID="$DATA_DIR/php-fpm.pid"
PHPBB_DIR="$FORUM_DIR/phpbb"
LOG_DIR="$DATA_DIR/logs"

mkdir -p "$DATA_DIR" "$NGINX_DIR" "$LOG_DIR"

cleanup() {
    echo "Shutting down..."
    [ -f "$PHP_FPM_PID" ] && kill "$(cat "$PHP_FPM_PID")" 2>/dev/null || true
    [ -f "$DATA_DIR/nginx.pid" ] && kill "$(cat "$DATA_DIR/nginx.pid")" 2>/dev/null || true
    if [ -S "$MYSQL_SOCKET" ]; then
        mysqladmin -u root --socket="$MYSQL_SOCKET" shutdown 2>/dev/null || true
    fi
    echo "Done."
}
trap cleanup EXIT

# --- Download phpBB if needed ---
if [ ! -d "$PHPBB_DIR" ]; then
    echo "Downloading phpBB 3.3.14..."
    curl -L "https://download.phpbb.com/pub/release/3.3/3.3.14/phpBB-3.3.14.tar.bz2" -o "$DATA_DIR/phpbb.tar.bz2"
    tar xjf "$DATA_DIR/phpbb.tar.bz2" -C "$FORUM_DIR"
    mv "$FORUM_DIR/phpBB3" "$PHPBB_DIR"
    rm "$DATA_DIR/phpbb.tar.bz2"
    echo "phpBB downloaded."
fi

# --- MySQL ---
if [ ! -d "$MYSQL_DATADIR" ]; then
    echo "Initializing MySQL..."
    mysqld --initialize-insecure --datadir="$MYSQL_DATADIR" --basedir="$(dirname "$(dirname "$(which mysqld)")")"
fi

echo "Starting MySQL..."
mysqld \
    --datadir="$MYSQL_DATADIR" \
    --socket="$MYSQL_SOCKET" \
    --pid-file="$MYSQL_PID" \
    --port=3307 \
    --log-error="$LOG_DIR/mysql.log" \
    --mysqlx=OFF \
    &

# Wait for MySQL
for i in $(seq 1 30); do
    if mysqladmin ping --socket="$MYSQL_SOCKET" -u root --silent 2>/dev/null; then
        break
    fi
    sleep 1
done

# Create phpbb database
mysql -u root --socket="$MYSQL_SOCKET" -e "CREATE DATABASE IF NOT EXISTS phpbb CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;"
mysql -u root --socket="$MYSQL_SOCKET" -e "CREATE USER IF NOT EXISTS 'phpbb'@'localhost' IDENTIFIED BY 'phpbb'; GRANT ALL ON phpbb.* TO 'phpbb'@'localhost'; FLUSH PRIVILEGES;"

echo "MySQL ready."

# --- PHP-FPM ---
cat > "$DATA_DIR/php-fpm.conf" <<FPMEOF
[global]
pid = $PHP_FPM_PID
error_log = $LOG_DIR/php-fpm.log
daemonize = yes

[www]
listen = $PHP_FPM_SOCKET
listen.mode = 0666
pm = dynamic
pm.max_children = 5
pm.start_servers = 2
pm.min_spare_servers = 1
pm.max_spare_servers = 3
FPMEOF

echo "Starting PHP-FPM..."
php-fpm -y "$DATA_DIR/php-fpm.conf"

# Wait for socket
for i in $(seq 1 10); do
    [ -S "$PHP_FPM_SOCKET" ] && break
    sleep 0.5
done

echo "PHP-FPM ready."

# --- Nginx ---
cat > "$NGINX_DIR/nginx.conf" <<NGEOF
worker_processes 1;
pid $DATA_DIR/nginx.pid;
error_log $LOG_DIR/nginx-error.log;
daemon off;

events { worker_connections 64; }

http {
    include $(nix-build '<nixpkgs>' -A nginx --no-out-link)/conf/mime.types;
    default_type application/octet-stream;
    access_log $LOG_DIR/nginx-access.log;
    sendfile on;
    client_max_body_size 10m;

    server {
        listen 8080;
        server_name localhost;
        root $PHPBB_DIR;
        index index.php app.php;

        location / {
            try_files \$uri \$uri/ /app.php\$is_args\$args;
        }

        location ~ \.php$ {
            fastcgi_pass unix:$PHP_FPM_SOCKET;
            fastcgi_index index.php;
            fastcgi_param SCRIPT_FILENAME \$document_root\$fastcgi_script_name;
            include $(nix-build '<nixpkgs>' -A nginx --no-out-link)/conf/fastcgi_params;
        }

        location ~ /\.ht {
            deny all;
        }
    }
}
NGEOF

echo "Starting Nginx on http://localhost:8080 ..."
echo ""
echo "==================================="
echo " phpBB is running at:"
echo " http://localhost:8080"
echo ""
echo " Go to http://localhost:8080/install to set up."
echo " DB settings for install wizard:"
echo "   Host: localhost:/path/to/mysql.sock"
echo "   Database: phpbb"
echo "   User: phpbb"
echo "   Password: phpbb"
echo "   Socket: $MYSQL_SOCKET"
echo "==================================="
echo ""

nginx -c "$NGINX_DIR/nginx.conf" -p "$NGINX_DIR"
