{
  description = "Discourse development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs { inherit system; };
      in
      {
        devShells.default = pkgs.mkShell {
          buildInputs = with pkgs; [
            # Ruby
            ruby_3_4
            bundler

            # Node.js & pnpm
            nodejs_22
            pnpm_10

            # Databases
            (postgresql_17.withPackages (ps: [ ps.pgvector ]))
            redis

            # Native gem dependencies
            libxml2
            libxslt
            libyaml
            zlib
            openssl
            pkg-config
            imagemagick

            # Build tools
            gcc
            gnumake
            git
            libiconv
          ] ++ pkgs.lib.optionals pkgs.stdenv.isDarwin [
            pkgs.libiconv
          ];

          shellHook = ''
            export PGDATA="$PWD/.pgdata"
            export REDIS_DIR="$PWD/.redis"
            export PGHOST="$PWD/.pgdata"

            # Initialize PostgreSQL if needed
            if [ ! -d "$PGDATA" ]; then
              echo "Initializing PostgreSQL..."
              initdb --no-locale --encoding=UTF8 -D "$PGDATA"
              # Configure unix socket in project dir
              echo "unix_socket_directories = '$PGDATA'" >> "$PGDATA/postgresql.conf"
              echo "listen_addresses = '''" >> "$PGDATA/postgresql.conf"
            fi

            mkdir -p "$REDIS_DIR"

            start_services() {
              echo "Starting PostgreSQL..."
              pg_ctl -D "$PGDATA" -l "$PGDATA/postgres.log" start 2>/dev/null || true

              echo "Starting Redis..."
              redis-server --daemonize yes --dir "$REDIS_DIR" --logfile "$REDIS_DIR/redis.log" --port 6379

              # Create discourse user/db if needed
              sleep 1
              createuser -h "$PGDATA" -s discourse 2>/dev/null || true
            }

            stop_services() {
              echo "Stopping services..."
              pg_ctl -D "$PGDATA" stop 2>/dev/null || true
              redis-cli shutdown 2>/dev/null || true
            }

            echo ""
            echo "Discourse dev shell ready!"
            echo "  start_services  - Start PostgreSQL & Redis"
            echo "  stop_services   - Stop PostgreSQL & Redis"
            echo ""
            echo "After starting services:"
            echo "  bundle install"
            echo "  pnpm install"
            echo "  bundle exec rake db:create db:migrate"
            echo "  bin/ember-cli -u"
            echo ""
          '';
        };
      });
}
