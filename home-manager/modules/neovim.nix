{ ... }:

# Neovim, managed declaratively. initLua (not sideloadInitLua) means Home
# Manager writes ~/.config/nvim/init.lua as a read-only store symlink, so:
#
#   - this file is the single source of truth; editing init.lua directly is
#     impossible, and hand-creating it would abort activation with a
#     "would be clobbered" error;
#   - every tweak needs a `home-manager switch`;
#   - because the config is a real file rather than a wrapper flag, BOTH the
#     system nvim (/run/current-system/sw/bin/nvim, from configuration.nix)
#     and this one read it. With sideloadInitLua the config would live only in
#     the wrapper's --cmd flag and the system binary would start unconfigured.

{
  programs.neovim = {
    enable = true;

    # Sets $EDITOR. Deliberately NOT viAlias/vimAlias: configuration.nix also
    # installs plain vim 9.2, and those aliases land in ~/.nix-profile/bin,
    # which precedes /run/current-system/sw/bin on PATH -- so `vim` would
    # silently stop being vim. Enable them here only after dropping vim from
    # environment.systemPackages.
    defaultEditor = true;
    viAlias = false;
    vimAlias = false;

    # Plugins come from nixpkgs, not a plugin manager -- there is no lazy.nvim
    # bootstrap because nix fetches them. Left empty on purpose: a starter set
    # is a taste decision, and nvim-treesitter.withAllGrammars alone pulls a
    # large closure. Add them here, e.g.
    #
    #   plugins = with pkgs.vimPlugins; [ telescope-nvim plenary-nvim ];
    #   extraPackages = with pkgs; [ ripgrep fd ];   # tools plugins shell out to
    #
    # (uncomment the `pkgs` argument in the module header when you do).
    plugins = [ ];

    initLua = ''
      -- Line numbers, relative for motions.
      vim.opt.number = true
      vim.opt.relativenumber = true

      -- Two-space indent, spaces not tabs.
      vim.opt.expandtab = true
      vim.opt.shiftwidth = 2
      vim.opt.tabstop = 2

      -- Search: incremental, case-insensitive until a capital is typed.
      vim.opt.ignorecase = true
      vim.opt.smartcase = true

      -- Keep context visible when scrolling to a file edge.
      vim.opt.scrolloff = 5

      -- Open splits where the eye expects them.
      vim.opt.splitright = true
      vim.opt.splitbelow = true

      -- Use the system clipboard. xclip is present on this box; without it
      -- yank/put stay confined to nvim's own registers.
      vim.opt.clipboard = "unnamedplus"

            -- Use the system clipboard. xclip is present on this box; without it
      -- yank/put stay confined to nvim's own registers.
      vim.opt.clipboard = "unnamedplus"

      vim.diagnostic.config({
        virtual_text = true,
        signs = true,
        underline = true,
        float = { border = 'rounded', source = true },
      })

      vim.api.nvim_create_autocmd('LspAttach', {
        callback = function(args)
          local buf = args.buf
          local map = function(lhs, rhs, desc)
            vim.keymap.set('n', lhs, rhs, { buffer = buf, desc = desc })
          end
          map('gd', vim.lsp.buf.definition,  'Go to definition')
          map('gD', vim.lsp.buf.declaration, 'Go to declaration')
          map('gr', vim.lsp.buf.references,  'Find references')
          map('K',  vim.lsp.buf.hover,       'Hover documentation')
          map('<leader>rn', vim.lsp.buf.rename, 'Rename symbol')
          map('<leader>f',  function() vim.lsp.buf.format({ async = true }) end,
              'Format buffer')
        end,
      })
    '';
  };
}
