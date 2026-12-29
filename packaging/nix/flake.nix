{
  description = "Bwliss — native Rust/Vulkan Wayland desktop suite and KitWM compositor";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs =
    {
      self,
      nixpkgs,
    }:
    let
      supportedSystems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs supportedSystems;
    in
    {
      packages = forAllSystems (
        system:
        let
          pkgs = import nixpkgs { localSystem.system = system; };
          lib = pkgs.lib;
          version = lib.removePrefix "v" (lib.strings.trim (builtins.readFile "${self}/VERSION"));
          isVendored = builtins.pathExists (self + "/vendor");

          commonNativeBuildInputs = with pkgs; [
            cargo
            rustc
            pkg-config
            gnumake
            cmake
            git
            ninja
            python3
            wayland-scanner
            makeWrapper
          ];

          commonBuildInputs = with pkgs; [
            wayland
            wayland-protocols
            libxkbcommon
            linux-pam
            libgbm
            libdrm
            libinput
            seatd
            systemd
            sdl3
            vulkan-loader
            vulkan-headers
            fontconfig
            dbus
            python3
          ];

          runtimeLibs = with pkgs; [
            wayland
            libxkbcommon
            linux-pam
            libgbm
            libdrm
            libinput
            seatd
            systemd
            sdl3
            vulkan-loader
            fontconfig
          ];

          rootVendor =
            if isVendored then
              null
            else
              pkgs.rustPlatform.importCargoLock {
                lockFile = "${self}/Cargo.lock";
                allowBuiltinFetchGit = true;
              };

          kitVendor =
            if isVendored then
              null
            else
              pkgs.rustPlatform.importCargoLock {
                lockFile = "${self}/kit/Cargo.lock";
                allowBuiltinFetchGit = true;
              };

          preloadVendor =
            if isVendored then
              null
            else
              pkgs.rustPlatform.importCargoLock {
                lockFile = "${self}/kit/preload/kit-gtk-nocsd/Cargo.lock";
                allowBuiltinFetchGit = true;
              };

          mkSuite =
            profile:
            pkgs.stdenv.mkDerivation {
              pname = "bwliss";
              inherit version;
              src = self;

              nativeBuildInputs = commonNativeBuildInputs;
              buildInputs = commonBuildInputs;

              dontConfigure = true;

              preBuild =
                ''
                  export CARGO_HOME="$TMPDIR/cargo-home"
                  mkdir -p "$CARGO_HOME"
                ''
                + (
                  if isVendored then
                    ""
                  else
                    ''
                      mkdir -p .cargo kit/.cargo kit/preload/kit-gtk-nocsd/.cargo
                      cp -f ${rootVendor}/.cargo/config.toml .cargo/config.toml
                      cp -f ${kitVendor}/.cargo/config.toml kit/.cargo/config.toml
                      cp -f ${preloadVendor}/.cargo/config.toml kit/preload/kit-gtk-nocsd/.cargo/config.toml
                    ''
                );

              buildPhase = ''
                runHook preBuild
                make SHELL=${pkgs.bash}/bin/bash \
                  CARGO_OFFLINE=1 \
                  PROFILE=${profile} \
                  PREFIX="$out" \
                  BINDIR="$out/bin" \
                  LIBDIR="$out/lib/bwliss" \
                  INCLUDEDIR="$out/include/bwliss" \
                  PKGCONFIGDIR="$out/lib/pkgconfig" \
                  DATADIR="$out/share" \
                  build
                runHook postBuild
              '';

              installPhase = ''
                runHook preInstall
                make SHELL=${pkgs.bash}/bin/bash \
                  CARGO_OFFLINE=1 \
                  SKIP_BUILD=1 \
                  PROFILE=${profile} \
                  PREFIX="$out" \
                  BINDIR="$out/bin" \
                  LIBDIR="$out/lib/bwliss" \
                  INCLUDEDIR="$out/include/bwliss" \
                  PKGCONFIGDIR="$out/lib/pkgconfig" \
                  DATADIR="$out/share" \
                  install

                for bin in bwliss-shell bwliss-files bwliss-screenshot bwliss-wallpaper bwliss-greeter configure-system kitwm kit-picker; do
                  if [ -x "$out/bin/$bin" ]; then
                    wrapProgram "$out/bin/$bin" \
                      --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath runtimeLibs}:$out/lib/bwliss" \
                      --prefix PATH : "${lib.makeBinPath (with pkgs; [ python3 dbus xwayland ])}" \
                      --set-default BWLISS_GLINT_LIBRARY "$out/lib/bwliss/libglint.so" \
                      --set-default KIT_GTK_NOCSD_LIB "$out/lib/bwliss/kit-gtk-nocsd.so"
                  fi
                done
                runHook postInstall
              '';

              passthru.providedSessions = [ "bwliss" ];

              meta = with lib; {
                description = "Bwliss native Rust/Vulkan Wayland desktop suite and KitWM compositor";
                homepage = "https://git.buwryy.net/bwliss/bwliss";
                license = with licenses; [
                  mpl20
                  gpl3Plus
                  asl20
                  mit
                  bsd3
                  ofl
                ];
                platforms = supportedSystems;
                mainProgram = "bwliss-session";
              };
            };
        in
        {
          default = self.packages.${system}.bwliss;
          bwliss = mkSuite "release";
          bwliss-debug = mkSuite "debug";
        }
      );

      devShells = forAllSystems (
        system:
        let
          pkgs = import nixpkgs { localSystem.system = system; };
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo
              rustc
              rust-analyzer
              clippy
              rustfmt
              just
              git
              gnumake
              pkg-config
              wayland-scanner
              python3
            ];

            buildInputs = with pkgs; [
              wayland
              wayland-protocols
              libxkbcommon
              linux-pam
              libgbm
              libdrm
              libinput
              seatd
              systemd
              sdl3
              vulkan-loader
              vulkan-headers
              fontconfig
              dbus
            ];

            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (
              with pkgs;
              [
                wayland
                libxkbcommon
                libgbm
                libdrm
                libinput
                seatd
                sdl3
                vulkan-loader
              ]
            );
          };
        }
      );

      formatter = forAllSystems (system: (import nixpkgs { localSystem.system = system; }).nixfmt);

      overlays.default = final: _prev: {
        inherit (self.packages.${final.stdenv.hostPlatform.system}) bwliss;
      };

      nixosModules.default =
        {
          config,
          lib,
          pkgs,
          ...
        }:
        let
          cfg = config.programs.bwliss;
        in
        {
          options.programs.bwliss = {
            enable = lib.mkEnableOption "Bwliss Wayland desktop suite and KitWM compositor";
            package = lib.mkOption {
              type = lib.types.package;
              default = self.packages.${pkgs.stdenv.hostPlatform.system}.bwliss;
              description = "The Bwliss desktop suite package to install.";
            };
            enableFilePortal = lib.mkOption {
              type = lib.types.bool;
              default = true;
              description = "Register bwliss-files as the org.freedesktop.impl.portal.FileChooser portal backend.";
            };
          };

          config = lib.mkIf cfg.enable {
            environment.systemPackages = [ cfg.package ];
            services.displayManager.sessionPackages = [ cfg.package ];
            fonts.packages = [ cfg.package ];
            hardware.graphics.enable = lib.mkDefault true;
            security.pam.services.bwliss = { };

            xdg.portal = lib.mkIf cfg.enableFilePortal {
              enable = true;
              extraPortals = [ cfg.package ];
              config.kit."org.freedesktop.impl.portal.FileChooser" = [ "bwliss" ];
            };
          };
        };
    };
}
