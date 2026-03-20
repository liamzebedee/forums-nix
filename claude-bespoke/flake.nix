{
  description = "Forum - classic BBForum-style discussion board";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let pkgs = nixpkgs.legacyPackages.${system}; in {
        devShells.default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc sqlite pkg-config ];
          shellHook = ''
            echo "=== Forum Dev ==="
            echo "  cargo run              (dev, port 5000)"
            echo "  cargo build --release  (prod binary)"
          '';
        };
      });
}
