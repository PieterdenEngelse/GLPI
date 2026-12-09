{
  description = "glpi-inv - GLPI inventory telemetry: axum backend + Dioxus web UI";

  # Every input a github: URL, so the flake is usable from any machine. Pinned
  # to the same nixpkgs revision the host system runs, to reuse what is already
  # in the store rather than fetching a second toolchain.
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

    # Only for the `windows` dev shell (installer plan, phase 1). nixpkgs'
    # rustc ships std for the host and wasm32 alone, and a cross rustc from
    # pkgsCross is built from source - hours, on a box that OOM-kills large
    # builds. fenix serves the upstream prebuilt rust-std for
    # x86_64-pc-windows-gnu, which is a download.
    fenix = {
      url = "github:nix-community/fenix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Only for `checks` (installer plan phase 5): building a Home Manager
    # configuration that uses homeManagerModules.default. The module itself
    # needs nothing from it.
    home-manager = {
      url = "github:nix-community/home-manager/release-26.05";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, fenix, home-manager }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};

      # nixpkgs ships wasm-bindgen-cli 0.2.121; dioxus 0.7.9 requires the CLI
      # to match the wasm-bindgen CRATE exactly, and dx aborts otherwise:
      #   Incorrect wasm-bindgen-cli version: project requires 0.2.130
      #   but version 0.2.121 is installed
      #
      # Pinning the crate DOWN is not available: js-sys 0.3.107 requires
      # wasm-bindgen 0.2.130, js-sys arrives via chrono in the backend, and
      # cargo resolves one version per workspace. So the tool moves up to meet
      # the crate rather than the crate down to meet the tool.
      #
      # buildWasmBindgenCli and not `.override { version = ...; }`: the
      # package in nixpkgs is wasm-bindgen-cli_0_2_121, whose function takes
      # only { buildWasmBindgenCli, fetchCrate, rustPlatform } - passing
      # `version` to it fails with "called with unexpected argument".
      # buildWasmBindgenCli is the builder nixpkgs exposes for exactly this.
      wasmBindgenCli = pkgs.buildWasmBindgenCli rec {
        src = pkgs.fetchCrate {
          pname = "wasm-bindgen-cli";
          version = "0.2.130";
          hash = "sha256-9Og1O/6/VC3sc5hBjoIWBErmLW2UHGMsTQO+6+m/dng=";
        };

        cargoDeps = pkgs.rustPlatform.fetchCargoVendor {
          inherit src;
          inherit (src) pname version;
          hash = "sha256-j81sUf1m5yXU4FJfGj7GV+hdqVCV8mRmNb0QIsMCjqw=";
        };
      };

      # ---------------------------------------------------------------
      # Release packages (installer plan, phase 4)
      #
      #   nix build .#glpi-inv-ui        the wasm bundle, built by dx
      #   nix build .#glpi-inv-static    Linux x86_64, static musl, UI embedded
      #   nix build .#glpi-inv-windows   Windows x86_64 .exe, UI embedded
      #
      # The flake sees only files git knows: a new source file must be at
      # least `git add -N`'d, or the build fails on a missing module.
      lib = pkgs.lib;
      version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
      gitRev = self.shortRev or self.dirtyShortRev or "unknown";

      # Only what cargo and dx read, so a docs edit does not rebuild.
      src = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [
          ./Cargo.toml
          ./Cargo.lock
          ./.cargo
          ./Dioxus.toml
          ./backend
          ./frontend/fro
          # Not tools/dist-gen: packaging tooling with its own Cargo.lock,
          # which ships nothing and must not rebuild the release.
          (lib.fileset.difference ./tools (lib.fileset.maybeMissing ./tools/dist-gen))
        ];
      };

      # Every crate in Cargo.lock, fetched once; all three builds share it.
      # Placeholder-then-mismatch is how this hash is obtained (toolchain-pins.md).
      cargoDeps = pkgs.rustPlatform.fetchCargoVendor {
        inherit src;
        name = "glpi-inv-${version}-vendor";
        # Changes whenever Cargo.lock does; refresh as above.
        hash = "sha256-O6mwX6gIBcvBEbT5tFJqpWMbAtotomM94jgMlOSP/R8=";
      };

      fx = fenix.packages.${system};
      mingw = pkgs.pkgsCross.mingwW64;
      musl = pkgs.pkgsCross.musl64;
      # Prebuilt upstream std for each target: building a cross std from
      # source is hours on this box.
      toolchainFor = target: fx.combine [
        fx.stable.cargo
        fx.stable.rustc
        fx.targets.${target}.stable.rust-std
      ];

      # The wasm bundle. dx in the sandbox, offline against the vendored
      # crates, with the same rustc / wasm-bindgen / wasm-opt as the dev
      # shell. The stylesheet is the COMMITTED output.css: no npm in here.
      glpi-inv-ui = pkgs.stdenv.mkDerivation {
        pname = "glpi-inv-ui";
        inherit version src cargoDeps;
        nativeBuildInputs = with pkgs; [
          rustPlatform.cargoSetupHook
          rustc
          cargo
          dioxus-cli
          wasmBindgenCli
          lld
          binaryen
        ];
        buildPhase = ''
          runHook preBuild
          export HOME=$TMPDIR
          dx build --release --package glpi-inv-frontend
          runHook postBuild
        '';
        installPhase = ''
          runHook preInstall
          cp -r target/dx/glpi-inv-frontend/release/web/public $out
          test -f $out/index.html
          runHook postInstall
        '';
      };

      # One backend build per target, the UI compiled in.
      backendFor = { target, cc, ext ? "", extraEnv ? { } }:
        pkgs.stdenv.mkDerivation ({
          pname = "glpi-inv-${target}";
          inherit version src cargoDeps;
          nativeBuildInputs = [
            pkgs.rustPlatform.cargoSetupHook
            (toolchainFor target)
            cc
          ];
          GLPI_INV_UI_DIR = glpi-inv-ui;
          GLPI_INV_GIT_REV = gitRev;
          buildPhase = ''
            runHook preBuild
            cargo build --frozen --release --package glpi-inv-backend \
              --features embed-ui --target ${target}
            runHook postBuild
          '';
          installPhase = ''
            runHook preInstall
            install -Dm755 target/${target}/release/glpi-inv-backend${ext} $out/bin/glpi-inv${ext}
            runHook postInstall
          '';
          # Stripped by the release profile; a Windows .exe must not be
          # touched by the host's strip.
          dontStrip = true;
          dontPatchELF = true;
        } // extraEnv);

      glpi-inv-static = backendFor {
        target = "x86_64-unknown-linux-musl";
        cc = musl.stdenv.cc;
        extraEnv = {
          CC_x86_64_unknown_linux_musl = "x86_64-unknown-linux-musl-gcc";
          AR_x86_64_unknown_linux_musl = "x86_64-unknown-linux-musl-ar";
          CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER = "x86_64-unknown-linux-musl-gcc";
          # Fully static: no interpreter, runs on any distro's kernel.
          CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS = "-C target-feature=+crt-static";
        };
      };

      glpi-inv-windows = backendFor {
        target = "x86_64-pc-windows-gnu";
        cc = mingw.stdenv.cc;
        ext = ".exe";
        extraEnv = {
          CC_x86_64_pc_windows_gnu = "x86_64-w64-mingw32-gcc";
          AR_x86_64_pc_windows_gnu = "x86_64-w64-mingw32-ar";
          CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "x86_64-w64-mingw32-gcc";
          CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS = "-L native=${mingw.windows.pthreads}/lib";
        };
      };
    in
    {
      packages.${system} = {
        inherit glpi-inv-ui glpi-inv-static glpi-inv-windows;
        default = glpi-inv-static;
      };

      # services.glpi-inv (installer plan 4.1). See nix/*.nix.
      nixosModules.default = import ./nix/nixos-module.nix self;
      homeManagerModules.default = import ./nix/hm-module.nix self;

      checks.${system} =
        let
          hmConfig = extra: (home-manager.lib.homeManagerConfiguration {
            inherit pkgs;
            modules = [
              self.homeManagerModules.default
              {
                home.username = "test";
                home.homeDirectory = "/home/test";
                home.stateVersion = "26.05";
                services.glpi-inv.enable = true;
              }
              extra
            ];
          }).activationPackage;
          hm = hmConfig {
            services.glpi-inv.settings = {
              GLPI_INV_SAMPLER = true;
              GLPI_INV_LDAP_USER_DN = "uid={},ou=people,dc=example,dc=local";
              RUST_LOG = "glpi_inv_backend=info tower_http=warn";
            };
          };
          # A credential in `settings` must stop evaluation.
          secretRefused = !(builtins.tryEval
            (hmConfig { services.glpi-inv.settings.GLPI_PASSWORD = "x"; }).drvPath).success;
        in
        {
          nixos-module = pkgs.testers.runNixOSTest (import ./nix/vm-test.nix self);
          nixos-module-switch = pkgs.testers.runNixOSTest (import ./nix/switch-test.nix self);

          hm-module = pkgs.runCommand "glpi-inv-hm-module-check" { } ''
            unit=${hm}/home-files/.config/systemd/user/glpi-inv.service
            cat $unit
            grep -q '^WantedBy=default.target$' $unit
            # skipped, not failed, until the env file exists
            grep -q '^ConditionPathExists=%h/.config/glpi-inv/env$' $unit
            # ExecStart is the wrapper that carries `settings`, and it is the
            # same glpi-inv the profile puts on PATH (nix/common.nix: one
            # definition for the service and the shell).
            exe=$(sed -n 's/^ExecStart=//p' $unit)
            case $exe in /nix/store/*-glpi-inv-configured-*/bin/glpi-inv) ;; *) echo "ExecStart is not the wrapper: $exe"; exit 1;; esac
            test "$(readlink -f ${hm}/home-path/bin/glpi-inv)" = "$exe"
            grep -q "GLPI_INV_SAMPLER.*'1'" $exe
            grep -q "RUST_LOG.*'glpi_inv_backend=info tower_http=warn'" $exe
            ! grep -q 'Environment=' $unit
            # And the wrapper really hands them to the binary: no credentials
            # needed for this subcommand-free probe of the environment.
            env -i $exe --version
            ${if secretRefused then "" else "echo 'GLPI_PASSWORD in settings was NOT refused'; exit 1"}
            touch $out
          '';
        };

      # Windows cross-compile of the backend:
      #   nix develop .#windows --command cargo build -p glpi-inv-backend \
      #     --target x86_64-pc-windows-gnu
      # A separate shell, so the default one keeps nixpkgs' rustc and nothing
      # about the everyday build changes.
      devShells.${system} = {
        windows =
          let
            fx = fenix.packages.${system};
            toolchain = fx.combine [
              fx.stable.cargo
              fx.stable.rustc
              fx.stable.clippy
              fx.targets.x86_64-pc-windows-gnu.stable.rust-std
            ];
            mingw = pkgs.pkgsCross.mingwW64;
          in
          pkgs.mkShell {
            packages = [ toolchain mingw.stdenv.cc pkgs.just ];
            # ring's build script compiles C and asm for the target; cc-rs
            # finds the compiler by these names.
            CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "x86_64-w64-mingw32-gcc";
            CC_x86_64_pc_windows_gnu = "x86_64-w64-mingw32-gcc";
            AR_x86_64_pc_windows_gnu = "x86_64-w64-mingw32-ar";
            # std links libpthread on windows-gnu; mingw's gcc does not carry it.
            CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS =
              "-L native=${mingw.windows.pthreads}/lib";
          };

        default = pkgs.mkShell {
          # This machine has NO system-wide Rust: rustc, cargo, gcc and the rest
          # were deliberately removed from environment.systemPackages. So this
          # shell is the only way to build, and it must carry the C toolchain
          # too - rustc shells out to `cc` for the final link.
          packages = with pkgs; [
            rustc
            cargo
            rustfmt
            clippy
            rust-analyzer
            gcc
            pkg-config

            # Dioxus 0.7. Keep the `dioxus` crate in frontend/ on the same minor
            # as this CLI: dx refuses to build a project whose dioxus version it
            # does not recognise.
            dioxus-cli
            wasmBindgenCli

            # The wasm32 linker. Without it the frontend fails with
            #   error: linker `lld` not found
            # on tracing-wasm and wasm-streams - a message that points at those
            # crates rather than at the missing tool, so it reads like a broken
            # dependency instead of an incomplete shell.
            lld

            # Node, for the Tailwind/daisyUI stylesheet only - nothing in this
            # project runs on it. The CSS is generated by `just css-build` and
            # the result is committed, so a clone can build the frontend without
            # ever running npm; this is here for regenerating it.
            #
            # The npm tree is the one part of this repo that does NOT come from
            # the pinned nixpkgs. That is a deliberate exception: tailwind and
            # daisyui are not packaged in a form dx can consume, and vendoring
            # them into Nix buys reproducibility for a build artefact that is
            # already committed.
            nodejs

            # wasm-opt, for `dx build --release`. Release builds alone run it,
            # so the shell looked complete right up to the first one and then
            # failed with "Failed to create wasm-opt instance: Missing
            # wasm-opt" - a message about dx's own plumbing that says nothing
            # about which package supplies the tool.
            #
            # It has to come from nixpkgs rather than from dx fetching its own
            # copy: there is no FHS here, so a downloaded dynamically-linked
            # binary finds no interpreter at /lib64 and cannot run at all.
            binaryen

            just
            curl
            jq

            # Linux packages (`just dist-linux`) and their container install
            # tests (`just test-install`, rootless - see that recipe).
            nfpm
            podman

            # The MSI (`just dist-windows`): wixl builds it from WiX XML on
            # Linux. Tests off: msitools 0.106's own bats suite fails inside
            # the sandbox here, and nothing else changes - the tools build.
            (msitools.overrideAttrs { doCheck = false; })
          ];

          # No fenix needed here, unlike the Windows cross-build in nixdash:
          # VERIFIED that nixpkgs' rustc 1.95 already ships wasm32-unknown-unknown
          # std (`ls $(rustc --print sysroot)/lib/rustlib` lists it), so the web
          # target builds with the stock toolchain.
          RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
          RUST_LOG = "glpi_inv_backend=debug,tower_http=warn";
        };
      };
    };
}
