{ pkgs ? import <nixpkgs> {} }:

let
  php = pkgs.php83.withExtensions ({ enabled, all }: enabled ++ [
    all.mysqli
    all.pdo_mysql
    all.gd
    all.imagick
    all.mbstring
    all.xml
    all.curl
    all.zip
    all.intl
    all.opcache
  ]);
in
pkgs.mkShell {
  buildInputs = [
    php
    pkgs.mysql80
    pkgs.nginx
  ];

  shellHook = ''
    export FORUM_DIR="$(pwd)"
    export MYSQL_DATADIR="$FORUM_DIR/.data/mysql"
    export MYSQL_SOCKET="$FORUM_DIR/.data/mysql.sock"
    export MYSQL_PID="$FORUM_DIR/.data/mysql.pid"
    export NGINX_DIR="$FORUM_DIR/.data/nginx"
    export PHP_FPM_SOCKET="$FORUM_DIR/.data/php-fpm.sock"
    echo "phpBB dev environment ready. Run ./start.sh to launch."
  '';
}
