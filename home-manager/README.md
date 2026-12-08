# ~/.config/home-manager

A copy of the Home Manager config for user `pde` on the dev machine: the Xfce
desktop, panel, screen scale, editor, Drive/OneDrive mounts, herdr, and the
apps started at login. `~/.config/home-manager` is the real one; refresh this
folder with

    rm -rf home-manager/* && git -C ~/.config/home-manager archive HEAD | tar -x -C home-manager --exclude='*.bak.*' --exclude='*.presplit.*'

(then restore this README). Apply on the machine with `home-manager switch`.
The system side is in `../nixos/`.

No secrets: the rclone OAuth tokens live outside the config (see the rclone modules).
