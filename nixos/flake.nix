# /etc/nixos/flake.nix
{
  description = "My NixOS system configuration";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05"; # Or your preferred channel

    # PHP ONLY - see ./glpi.nix. Pinned to a nixos-26.05 revision carrying
    # php 8.4.27, which fixes CVE-2026-109618 (CVSS 9.8) and CVE-2026-109619
    # (CVSS 9.2, in CISA's Known Exploited Vulnerabilities catalog). The php
    # in the main nixpkgs pin above is 8.4.26 and vulnerable to both.
    #
    # Why a second input instead of just moving `nixpkgs` forward: the bump
    # forces a from-source rebuild of claude-code, which is not in
    # cache.nixos.org, and that OOM-killed the nix-daemon on this 7.5 GB box.
    # Nothing but PHP is taken from here, so the two revisions never meet.
    #
    # Deliberately does NOT follow nixpkgs - following it would pull php back
    # to 8.4.26 and defeat the entire point.
    nixpkgs-php.url = "github:NixOS/nixpkgs/08d3a97586f6b6343b3b5e799980773629432610";

    # CLAUDE CODE ONLY. nixos-26.05 carries 2.1.223 at every revision and
    # Fable 5.1 needs 2.1.255+, so the main pin cannot supply it by moving
    # forward - the current channel has the exact version already installed.
    # Unstable has 2.1.332.
    #
    # A separate input rather than moving `nixpkgs`, for the same reason as
    # the php pin above: nothing but claude-code is taken from here, so the
    # two revisions never meet.
    #
    # The OOM warning on the php input does NOT apply here. nixpkgs no
    # longer builds claude-code from source - its src is a prebuilt binary,
    # claude.zst, fetched from downloads.claude.ai - so this costs one
    # 96 MiB download and two trivial derivations, not a compile.
    nixpkgs-claude.url = "github:NixOS/nixpkgs/nixos-unstable";
    
    # 1. Add the hermes-agent input
    hermes-agent = {
      url = "github:NousResearch/hermes-agent";
      inputs.nixpkgs.follows = "nixpkgs"; 
    };
  };

  outputs = { self, nixpkgs, hermes-agent, ... }@inputs: {
    nixosConfigurations.nixos = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux"; # Or "aarch64-linux" for ARM

      # Makes every input reachable from any module as the `inputs` argument.
      # glpi.nix uses it to take php from nixpkgs-php.
      specialArgs = { inherit inputs; };

      modules = [
        # 2. Import the Hermes NixOS module here
        hermes-agent.nixosModules.default
        
        # 3. Your existing configuration
        ./configuration.nix
      ];
    };
  };
}
