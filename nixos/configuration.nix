# configuration.nix for the fresh systemd-boot install.
#
# Carries over everything worked out on 2026-10-01: zram, the zram sysctls,
# and the trimmed Intel microcode. The GRUB block is replaced by systemd-boot,
# which is viable again because the ESP is now 1 GiB instead of 100 MB.
#
# 2026-10-02: GNOME replaced by Xfce (gdm -> lightdm, Wayland -> X11).
# Rationale and apply procedure: ~/Documents/xfce.md
#
# Install with:
#   cp this file to /mnt/etc/nixos/configuration.nix after nixos-generate-config
#   (keep the generated hardware-configuration.nix as-is)

{ config, lib, pkgs, inputs, ... }:

{
  imports =
    [ # Include the results of the hardware scan.
      ./hardware-configuration.nix
      ./sound-es8336.nix
      ./mariadb-test.nix
      ./vuescan.nix
      ./heidisql.nix
      ./glpi.nix
      ./glpi-agent.nix
      ./nginx-tuning.nix
      ./php-tuning.nix
      ./mailpit.nix
      ./openldap.nix
    ];

  # ... other system options ...

  nix.extraOptions = ''
    bash-prompt = "\[\033[1;34m\][nix-develop]\[\033[0m\]"
  ''; 

  # Change directory color from dark blue to cyan
  programs.bash.interactiveShellInit = ''
    export LS_COLORS="$LS_COLORS:di=01;36"
  ''; 

  # ... rest of your configuration ...

  # systemd-boot, on a 1 GiB ESP carved out of the old root partition. The
  # previous install had a 100 MB ESP boxed in by the Microsoft reserved
  # partition and a live Windows install, which fits exactly one generation -
  # kernel upgrades could not complete. At ~39 MB per generation (12.9 MB
  # kernel + 26.2 MB trimmed initrd), 1 GiB holds about 26; 15 leaves margin.
  boot.loader.systemd-boot.enable = true;
  boot.loader.systemd-boot.configurationLimit = 15;
  boot.loader.efi.canTouchEfiVariables = true;

  # The generation entries compose to a 94-character title, e.g.
  #   NixOS (Generation 27 NixOS Yarara 26.05... (Linux 6.18.56), built on 2026-10-17)
  # The build date sits at the very end, so on the firmware's usual 80x25
  # console it is the first thing truncated - the menu shows everything except
  # the one field that tells same-day generations apart. "max" takes the
  # highest-numbered mode the firmware offers, which is wide enough for the
  # whole line. Drop to "auto" or "2" if the text ends up too small.
  boot.loader.systemd-boot.consoleMode = "max";

  # Windows lives on its own ESP (nvme0n1p1), which systemd-boot does not scan,
  # so it is not auto-detected the way it would be on a shared ESP. This adds
  # the menu entry manually.
  #
  # The entry does not chainload bootmgfw.efi directly: it boots the EDK2 UEFI
  # shell and tells it to execute Bootmgfw.efi on a given device handle, so the
  # shell binary is installed on the ESP automatically by this option.
  #
  # efiDeviceHandle is a UEFI handle and must be READ off this machine - it is
  # not derivable from the partition table, and the handle names bear no
  # relation to partition numbers. Read from the EDK2 shell on 2026-10-02:
  #
  #   Shell> map -c
  #     HD0b: Alias(s):FS0:;BLK1:     <- nvme0n1p1, the Windows ESP
  #     HD0e: Alias(s):FS1:;BLK4:     <- nvme0n1p4, this install's ESP (/boot)
  #
  #   Shell> ls HD0b:\EFI
  #     Boot   Linux   Microsoft   NixOS-boot-efi
  #
  # HD0b is identified as the Windows ESP by containing Microsoft, which
  # /boot/EFI does not (it has BOOT, Linux, nixos, systemd). The stray Linux
  # and NixOS-boot-efi dirs there are leftovers from the previous GRUB install
  # on that 100 MB ESP.
  #
  # The HD0b form is used rather than the FS0 alias: map -c handles are the
  # consistent ones, while FS numbering can shift between boots.
  #
  # BitLocker is not in use (blkid reports nvme0n1p3 as plain ntfs), so
  # chainloading will not disturb the TPM PCRs. If BitLocker is ever enabled,
  # set boot.loader.systemd-boot.rebootForBitlocker = true, which boots Windows
  # via the BootNext EFI variable instead so the TPM can unseal the key.
  #
  # Windows also stays reachable from the firmware boot menu regardless.
  boot.loader.systemd-boot.edk2-uefi-shell.enable = true;
  boot.loader.systemd-boot.windows."11" = {
    title = "Windows 11";
    efiDeviceHandle = "HD0b";
    sortKey = "z_windows";       # sorts below the NixOS entries
  };
  # The stock intel-ucode.img carries microcode for every Intel CPU ever made:
  # 14.5 MB, and it rides in the initrd's leading cpio, which the kernel
  # requires to be *uncompressed* (microcode loads before any decompressor).
  # Trimming it to this laptop's signature takes it to ~105 KB, which cuts the
  # initrd from 40.6 MB to 26.2 MB. On systemd-boot that saving is multiplied
  # by every generation kept on the ESP.
  #
  # 0x000806ec = Core i3-10110U (family 6, model 142, stepping 12). Verified to
  # contain rev 0x0100, which is what /proc/cpuinfo reports loading.
  # NOTE: this pins the microcode to this CPU. Moving the disk to different
  # hardware boots fine but silently applies no microcode update - regenerate
  # the signature (`iucode_tool --scan-system`) if the machine ever changes.
  boot.initrd.prepend = lib.mkForce [
    "${pkgs.runCommand "intel-ucode-806ec.img" {
        nativeBuildInputs = [ pkgs.cpio pkgs.iucode-tool ];
      } ''
        mkdir extracted && cd extracted
        cpio -id < ${pkgs.microcode-intel}/intel-ucode.img
        iucode_tool -s 0x000806ec --write-earlyfw=$out kernel/x86/microcode/GenuineIntel.bin
      ''}"
  ];

  # 7.5 GB of RAM and no swap device at all, so the kernel had no cushion: on
  # 2026-10-01 it OOM-killed a nix-build outright rather than paging anything
  # out. zram is compressed swap held in RAM - far faster than an SSD swapfile.
  zramSwap = {
    enable = true;
    algorithm = "zstd";
    memoryPercent = 50; # ~3.7 GB of zram, holding roughly 2-3x that once compressed
  };

  boot.kernel.sysctl = {
    # Paging to zram is cheap, unlike paging to disk. The default swappiness of
    # 60 is tuned for spinning rust and leaves zram largely unused while the
    # kernel evicts the page cache instead.
    "vm.swappiness" = 180;
    # Swap readahead is pure waste on zram: pages decompress individually, so
    # fetching neighbours just burns CPU.
    "vm.page-cluster" = 0;
  };

  networking.hostName = "nixos";

  nix.settings.experimental-features = [ "nix-command" "flakes" ];

  nixpkgs.config.allowUnfree = true;

  # Configure network connections interactively with nmcli or nmtui.
  networking.networkmanager.enable = true;
  networking.networkmanager.wifi.backend = "iwd";
# Forceer uitschakeling wpa_supplicant en gebruik iwd

  networking.wireless.enable = lib.mkForce false;
  networking.wireless.iwd.enable = lib.mkForce true;

  time.timeZone = "Europe/Amsterdam";

  # Load-bearing under Xfce, unlike under GNOME where it only supplied
  # XWayland for X11-only clients: the Xfce session itself is an X11 session.
  # The experimental Wayland session (xfce.enableWaylandSession) is deliberately
  # not used - it defaults to the labwc compositor rather than xfwm4, and this
  # 1920x1080 panel gains nothing from Wayland.
  services.xserver.enable = true;

  # Enable the Xfce Desktop Environment.
  services.xserver.displayManager.lightdm.enable = true;
  services.xserver.desktopManager.xfce.enable = true;

  # OneDrive in Thunar. gvfs is built with its onedrive backend (libmsgraph),
  # but that backend mounts only accounts GNOME Online Accounts already holds,
  # and GOA's D-Bus name org.gnome.OnlineAccounts is not activatable unless the
  # package is installed system-wide - which the Xfce module does not do, it
  # pulls GOA in only as a gvfs library dependency. Without this, Thunar's
  # sidebar has nothing to show: gvfs-goa-volume-monitor runs but enumerates
  # zero accounts.
  #
  # There is no equivalent switch for Google Drive: gvfs removed its google
  # backend upstream in 1.58 (libgdata unmaintained, Google retired the
  # out-of-band OAuth flow it used), and this is gvfs 1.60 - hence rclone below.
  services.gnome.gnome-online-accounts.enable = true;

  # Printing. CUPS is the print server; nothing prints without it, and it is
  # not enabled by default on NixOS. `drivers` is the whole mechanism - a
  # driver here is a package that drops PPDs and filter binaries where CUPS
  # looks, not something an installer puts into a system directory.
  #
  # hplipWithPlugin, NOT hplip, and that is forced by this printer rather
  # than chosen. The Color LaserJet Pro MFP M176n speaks Hbpl1, a host-based
  # language whose encoder HP ships only as a binary blob. HPLIP's own model
  # database says so - in share/hplip/data/models/models.dat:
  #
  #   [hp_color_laserjet_pro_mfp_m176n]
  #   plugin=1            <- 1 is PLUGIN_REQUIRED, not PLUGIN_OPTIONAL
  #   plugin-reason=65    <- 0x1 PRINTING_SUPPORT | 0x40 SCANNING_SUPPORT
  #
  # So plain hplip does not print on it at all. The PPD is there and the
  # queue sets up fine, which is the trap: the failure is at print time, not
  # at configure time. hplipWithPlugin is unfree; allowUnfree is already set
  # above, so nothing else is needed for it.
  services.printing = {
    enable = true;
    drivers = [ pkgs.hplipWithPlugin ];
  };

  # Trust GLPI's own certificate system-wide.
  #
  # It is self-signed, so without an anchor every tool that uses the system
  # bundle fails with X509_V_ERR_DEPTH_ZERO_SELF_SIGNED_CERT (18) - which
  # reads as a server fault rather than as a missing anchor, and that is the
  # reason this is here rather than left to --cacert on each call. Nothing
  # already configured changes: nginx is unaffected, and glpi-agent keeps its
  # explicit ca-cert-file.
  #
  # A Nix PATH, not a string. A string path is read by the build sandbox,
  # which cannot see /var/lib - so the file is copied in beside this config
  # and referenced relatively, which puts it in the store at eval time. It
  # holds no private key, so the store being world-readable costs nothing.
  # And it has to be `git add`-ed: /etc/nixos is a git repo and a flake
  # cannot see an untracked file.
  #
  # Browsers are NOT covered by this. Chromium-family browsers read their own
  # NSS store at ~/.pki/nssdb and Firefox carries its own too, so each needs
  # the certificate loaded separately - see gl-client-serv.md section 9.4.
  security.pki.certificateFiles = [ ./glpi-server-cert.pem ];

  # Discovery. A network printer announces itself over mDNS, and without
  # this it has to be added by IP by hand - which then breaks silently the
  # next time the DHCP lease moves it. nssmdns4 is what puts .local names
  # into name resolution; openFirewall opens UDP 5353 for the responses.
  services.avahi = {
    enable = true;
    nssmdns4 = true;
    openFirewall = true;

    # Resolving other hosts' .local names and ANNOUNCING our own are separate
    # switches, and only the first is on by default. Without publish, avahi
    # finds the printer above but `getent hosts nixos.local` returns nothing
    # and no client can reach this machine by name - which is exactly how
    # GLPI's agents are configured to find it. addresses is what publishes
    # the A record; the hostname itself is config.networking.hostName.
    publish = {
      enable = true;
      addresses = true;
      workstation = true;
    };
  };

  # Define a user account. No password here: this repo is pushed, and a hash
  # can be cracked offline. users.mutableUsers is left at its default (true),
  # so the password lives in /etc/shadow and survives every rebuild; on a
  # fresh install the account starts locked -- see README.md.
  users.users.pde = {
    isNormalUser = true;
    extraGroups = [ "wheel" "networkmanager" "hermes" "mysql" ]; # Enable 'sudo' for the user.
    packages = with pkgs; [
      tree
      # Chromium-based browser driven by Claude Code's Chrome integration.
      # Belongs in pde's profile, not root's: the extension's native
      # messaging host is looked up under the browser user's $HOME.
      google-chrome
    ];
  };

  programs.firefox.enable = true;

  environment.systemPackages = with pkgs; [
    vscodium
    git
    vim
    unzip
    neovim
    # claude-code from the `nixpkgs-claude` input, NOT from `pkgs`: the main
    # pin has 2.1.223 and Fable 5.1 needs 2.1.255+.
    #
    # `import` with an explicit config rather than `.legacyPackages`: a second
    # nixpkgs instance does not inherit the `nixpkgs.config.allowUnfree` set
    # below, and claude-code is unfree, so legacyPackages fails the licence
    # check with "Package 'claude-code' has an unfree license".
    (import inputs.nixpkgs-claude {
      inherit (pkgs.stdenv.hostPlatform) system;
      config.allowUnfree = true;
    }).claude-code
    xdgmenumaker
    zip
    fontconfig
    iw
    libreoffice
    # XFCE Graphical tools
  xarchiver
  thunar-archive-plugin
    # Claude Code's /copy silently does nothing when no clipboard tool is
    # present, and it probes for one only at startup - so this must be
    # installed before launching it. anthropics/claude-code#67486
    #
    # xclip, not wl-clipboard: the Xfce session is X11, so there is no
    # WAYLAND_DISPLAY for wl-copy to talk to.
    xclip

    # X11 keeps the CLIPBOARD selection inside the source application, so
    # closing the app you copied from loses the clipboard. GNOME hid this;
    # Xfce ships no clipboard manager by default. clipman keeps the contents
    # alive after the source window exits. It autostarts via the XDG autostart
    # entry the package installs, and can also sit in the panel as a plugin.
    xfce4-clipman-plugin

    # CPU, memory and swap bars for the panel. xfce4-panel ships no load
    # monitor at all, and this one plugin covers all three rather than needing
    # cpugraph plus something else for memory.
    #
    # The panel finds it exactly as it finds xfce4-clipman-plugin above: NixOS
    # links both share/xfce4/panel/plugins and lib/xfce4/panel/plugins from
    # systemPackages into /run/current-system/sw, and the plugin's relative
    # X-XFCE-Module=systemload resolves against the latter. Verified by
    # libclipman.so already resolving there the same way.
    #
    # Top-level attribute, not xfce.xfce4-systemload-plugin: that path is
    # deprecated and warns on every evaluation.
    #
    # Installing the package only makes the plugin available. It still has to
    # be added to a panel to appear - that lives in xfconf, not here.
    xfce4-systemload-plugin

    # Adds the Microsoft 365 account that the gvfs onedrive backend then
    # surfaces in Thunar. Xfce ships no Online Accounts panel and GOA has no
    # CLI, so some GTK front end is required; this is the standalone one.
    # gnome-control-center's panel works too but drags in most of GNOME.
    gnome-online-accounts-gtk

    # Google Drive, which gvfs can no longer do (see the comment on
    # services.gnome.gnome-online-accounts.enable above). rclone mounts the
    # remote over FUSE as an ordinary directory, which Thunar browses with no
    # backend involved. Needs a one-off interactive `rclone config` to
    # complete Google's OAuth flow - there is no declarative substitute.
    rclone

    # Euro-Office's desktop editors, the European sovereignty fork of
    # ONLYOFFICE. Not in nixpkgs, and upstream publishes no desktop release
    # asset, so this builds the .deb from a CI artifact.
    #
    # Pinned by content hash, never by path or URL: the artifact's download link
    # expires 2026-12-31 and is no part of the build. Rebuilding needs that .deb
    # in the store - ~/euro-office-desktopeditors/deb/ holds the copy to back up,
    # and requireFile prints restore instructions if it goes missing. A newer
    # artifact will not match this hash; that is deliberate, not a breakage.
    #
    # The editors bundle their own Qt 6.10.1, CEF and ICU, and are installed
    # unpatched inside an FHS env: autoPatchelf corrupts a symbol name in this
    # binary's .dynstr and it dies at startup. See the long comment in
    # euro-office-desktopeditors.nix before reaching for autoPatchelfHook.
    (pkgs.callPackage ./euro-office-desktopeditors.nix {
      debHash = "sha256-U9JUgOhiknZ7iA9knRStw4wgmzBJJXlpV1NRIYXX4S8=";
      debName = "euro-office-euro-office_9.3.1-dev.1_amd64.deb";
      version = "9.3.1";
      browser = pkgs.google-chrome;
    })

    # lsusb, to read a device's vendor:product off the bus. VueScan carries its
    # own drivers and never goes through SANE, so there is no scanimage -L to
    # list scanners - matching the ID against the 3197 rules in
    # 60-vuescan.rules (see ./vuescan.nix) is how you tell whether a scanner is
    # covered, and sysfs spelunking under /sys/bus/usb/devices is the only
    # alternative.
    usbutils
  ];

  # Bridging X11's two selections, system-wide. xfce4-terminal reads
  # terminalrc through XDG_CONFIG_DIRS, which begins with /etc/xdg, so this is
  # the reproducible default - unlike a dotfile in $HOME, which a reinstall
  # loses. A per-user ~/.config/xfce4/terminal/terminalrc still overrides this,
  # and that is what the Preferences dialog writes, so the GUI keeps working.
  #
  # MiscCopyOnSelect - X11 keeps PRIMARY (filled by selecting, pasted with
  #   middle-click or Shift+Insert) separate from CLIPBOARD (filled by
  #   Ctrl+Shift+C, pasted with Ctrl+Shift+V). Selecting text left CLIPBOARD
  #   empty, so Ctrl+Shift+V pasted nothing at all. This bridges the two.
  #
  # MiscShowUnsafePasteDialog - suppresses the confirmation popup shown when
  #   pasted text contains a newline. That dialog exists because a trailing
  #   newline makes a pasted command execute immediately; it is disabled here
  #   deliberately, as a convenience traded against that guard.
  environment.etc."xdg/xfce4/terminal/terminalrc".text = ''
    [Configuration]
    MiscCopyOnSelect=TRUE
    MiscShowUnsafePasteDialog=FALSE
  '';

  # Claude Code writes ~/.claude/chrome/chrome-native-host with a #!/bin/bash
  # shebang, but NixOS ships only /bin/sh, so Chrome cannot exec the native
  # messaging host and the extension reports "not connected". Providing
  # /bin/bash fixes it durably; hand-patching the shebang is undone every time
  # Claude regenerates that file. anthropics/claude-code#17347
  systemd.tmpfiles.rules = [
    "L+ /bin/bash - - - - ${pkgs.bash}/bin/bash"
  ];

environment.sessionVariables = {
    HERMES_HOME = "/var/lib/hermes/.hermes";
  };

  # Add Hermes right at the end
  services.hermes-agent = {
    enable = true;
    addToSystemPackages = true;
    settings.model.default = "poolside/laguna-s-2.1:free";  
    environmentFiles = [ "/var/lib/hermes/env" ];
    environment.HERMES_SKIP_CHMOD = "1";
    container.enable = false;
    container = {
    hostUsers = [ "pde" ]; 
    };
  };

  # ✅ Correct location for preStart
systemd.services.hermes-agent.preStart = ''
  # Ensure the parent directory is traversable
  chmod 755 /var/lib/hermes
  
  # Force ownership and permissions recursively
  chown -R hermes:hermes /var/lib/hermes/.hermes
  find /var/lib/hermes/.hermes -type d -exec chmod 2770 {} \;
  find /var/lib/hermes/.hermes -type f -exec chmod 660 {} \;
'';

  # Same release as the previous install - do not bump this on a reinstall of
  # the same NixOS version.
  system.stateVersion = "26.05";

  # GLPI: see ./glpi.nix for the whole deployment and its reasoning.
  services.glpi.enable = true;

  # Serve GLPI to the LAN over HTTPS as well as to loopback over HTTP. The
  # certificate is self-signed and generated on first boot; clients trust it
  # by being handed the certificate itself, not by disabling verification.
  services.glpi.lan.enable = true;

  # Nightly refresh of the LDAP users already in GLPI from directory 1,
  # "Company directory" (openldap.nix), at 03:00. Off by default in the
  # module since 2026-12-09; it was removed by accident once when the module
  # without it was copied over this file's glpi.nix.
  services.glpi.ldapSync.enable = true;

  # This machine inventories ITSELF, which is also the end-to-end test of the
  # client-server path: it goes out over the network to nixos.local and comes
  # back as an asset, exercising mDNS, the firewall, TLS and the inventory
  # endpoint exactly as a remote client does.
  services.glpi-agent = {
    enable = true;
    server = "https://${config.services.glpi.hostname}/";
    caCertFile = "${config.services.glpi.lan.tlsDir}/cert.pem";
  };

}
