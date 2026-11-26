{
  description = "Breach: a desktop frontend for the KytyPS5 emulator";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      lib = pkgs.lib;

      # Loaded at runtime with dlopen (winit, wgpu, glow).
      runtimeLibs = with pkgs; [
        vulkan-loader
        libGL
        wayland
        libxkbcommon
        libx11
        libxcursor
        libxrandr
        libxi
      ];
      driverLibPath = "/run/opengl-driver/lib";
      breach = pkgs.rustPlatform.buildRustPackage {
        pname = "breach";
        version = "0.1.0";
        src = lib.fileset.toSource {
          root = ./.;
          fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./crates ./assets ];
        };
        cargoLock.lockFile = ./Cargo.lock;
        cargoBuildFlags = [ "-p" "breach" ];
        # The check phase runs the whole test suite, not just the app crate.
        cargoTestFlags = [ "--workspace" ];
        nativeBuildInputs = with pkgs; [ pkg-config makeWrapper ];
        # nixpkgs makes aws-lc-sys (rustls) and zstd-sys link system libraries.
        buildInputs = with pkgs; [ udev aws-lc zstd ];
        postInstall = ''
          wrapProgram $out/bin/breach \
            --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}:${driverLibPath}
          install -Dm644 assets/breach.desktop $out/share/applications/breach.desktop
          install -Dm644 assets/breach.svg $out/share/icons/hicolor/scalable/apps/breach.svg
          install -Dm644 assets/breach.png $out/share/icons/hicolor/256x256/apps/breach.png
        '';
        meta = {
          description = "Desktop frontend for the KytyPS5 emulator";
          license = lib.licenses.gpl2Plus;
          mainProgram = "breach";
          platforms = [ system ];
        };
      };
      # `nix flake check`: what CI runs. The package build includes the tests.
      checks = {
        build = breach;
        clippy = breach.overrideAttrs (old: {
          pname = "breach-clippy";
          nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy ];
          buildPhase = ''
            runHook preBuild
            cargo clippy --workspace --all-targets --offline -- -D warnings
            runHook postBuild
          '';
          doCheck = false;
          installPhase = "touch $out";
        });
        fmt = pkgs.runCommand "breach-fmt" { nativeBuildInputs = [ pkgs.rustfmt ]; } ''
          cd ${breach.src}
          find crates -name '*.rs' -print0 | xargs -0 rustfmt --check --edition 2024
          touch $out
        '';
      };
    in
    {
      packages.${system}.default = breach;
      checks.${system} = checks;
      apps.${system}.default = {
        type = "app";
        program = "${breach}/bin/breach";
        meta.description = breach.meta.description;
      };

      devShells.${system}.default = pkgs.mkShell {
        buildInputs = runtimeLibs;
        nativeBuildInputs = with pkgs; [ pkg-config cargo rustc clippy rustfmt ];
        # gilrs (libudev) at build time.
        packages = [ pkgs.udev ];
        LD_LIBRARY_PATH = lib.makeLibraryPath runtimeLibs + ":${driverLibPath}";
      };
    };
}
