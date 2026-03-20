{
  description = "Local Hacker News (Anarki) instance";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f {
        pkgs = import nixpkgs { inherit system; };
      });
    in
    {
      devShells = forAllSystems ({ pkgs }: {
        default = pkgs.mkShell {
          buildInputs = [
            pkgs.racket
            pkgs.git
            pkgs.rlwrap
          ];

          shellHook = ''
            # arc.sh on macOS expects greadlink; provide a shim using realpath
            if [ "$(uname)" = "Darwin" ] && ! command -v greadlink &>/dev/null; then
              _bindir="$(mktemp -d)"
              cat > "$_bindir/greadlink" << 'WRAPPER'
#!/usr/bin/env bash
# Emulate greadlink -f using realpath
if [ "$1" = "-f" ]; then
  shift
  exec realpath "$@"
else
  exec realpath "$@"
fi
WRAPPER
              chmod +x "$_bindir/greadlink"
              export PATH="$_bindir:$PATH"
            fi

            if [ ! -d anarki ]; then
              echo "Cloning anarki..."
              git clone https://github.com/arclanguage/anarki.git
              echo "Installing sha package..."
              raco pkg install --auto sha
            fi

            echo ""
            echo "=== Hacker News (Anarki) ==="
            echo "Run:  ./run.sh [admin-username] [port]"
            echo "Then: http://localhost:8070"
            echo ""
          '';
        };
      });
    };
}
