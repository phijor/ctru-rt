{
  description = "Description for the project";

  inputs = {
    flake-parts.url = "github:hercules-ci/flake-parts";
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-flake.url = "github:juspay/rust-flake";
    rust-flake.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs =
    inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      imports = [
        inputs.rust-flake.flakeModules.default
        inputs.rust-flake.flakeModules.nixpkgs
      ];
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
        "x86_64-darwin"
      ];
      perSystem =
        {
          config,
          self',
          inputs',
          pkgs,
          system,
          lib,
          ...
        }:
        {
          # Mikage's repository declares no license, so its derivation is marked unfree
          nixpkgs.config.allowUnfreePredicate = pkg: builtins.elem (lib.getName pkg) [ "mikage" ];

          packages = lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
            mikage = pkgs.callPackage ./nix/mikage { };
          };

          devShells.default = pkgs.mkShell {
            inputsFrom = [ self'.devShells.rust ];
            packages = [
              pkgs.azahar
              # Unpack system titles (e.g. sysmodules from the Mikage NAND) for disassembly
              pkgs.ctrtool
              pkgs.rustfmt
              pkgs.rust-analyzer
            ]
            ++ lib.optionals pkgs.stdenv.hostPlatform.isLinux [ self'.packages.mikage ];
          };
        };
    };
}
