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
        nativeBuildInputs = with pkgs; [ pkg-config makeWrapper ];
        # nixpkgs makes aws-lc-sys (rustls) and zstd-sys link system libraries.
        buildInputs = with pkgs; [ udev aws-lc zstd ];
        postInstall = ''
          wrapProgram $out/bin/breach \
            --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}:${driverLibPath}
          install -Dm644 assets/breach.desktop $out/share/applications/breach.desktop
        '';
        meta = {
          description = "Desktop frontend for the KytyPS5 emulator";
          license = lib.licenses.gpl2Plus;
          mainProgram = "breach";
          platforms = [ system ];
        };
      };
    in
    {
      packages.${system}.default = breach;
      apps.${system}.default = {
        type = "app";
        program = "${breach}/bin/breach";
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
