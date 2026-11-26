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
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        buildInputs = runtimeLibs;
        nativeBuildInputs = with pkgs; [ pkg-config cargo rustc clippy rustfmt ];
        # gilrs (libudev) at build time.
        packages = [ pkgs.udev ];
        LD_LIBRARY_PATH = lib.makeLibraryPath runtimeLibs + ":${driverLibPath}";
      };
    };
}
