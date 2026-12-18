# retty

retty is a GPU-accelerated terminal emulator for macOS and Linux, written
in Rust. Choose a profile for the amber glow of a classic CRT or the crisp
text of a modern display, then fine-tune the fonts, scanlines, and screen
curvature.

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/amber.png" alt="fastfetch showing an amber Apple logo and terminal details on a curved screen"><br>
      <strong>Amber</strong> · fastfetch
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/boring.png" alt="Rust source in Neovim on the left and its rainbow output on the right"><br>
      <strong>Boring</strong> · Neovim and Cargo in split panes
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/monochrome-green.png" alt="Green CPU and memory graphs with btop active between the nvim and zsh tabs"><br>
      <strong>Monochrome Green</strong> · btop and tabs
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/commodore-64.png" alt="A ringed planet above the word RETTY in light blue ASCII art"><br>
      <strong>Commodore 64</strong> · ASCII art
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/simple.png" alt="Syntax-highlighted Python code above a bar chart of lines of Rust per crate"><br>
      <strong>Simple</strong> · bat and Python
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/futuristic.png" alt="A glowing pink sun over blue mountains and a perspective grid drawn with block characters"><br>
      <strong>Futuristic</strong> · ANSI art
    </td>
  </tr>
</table>

## Features

- **CRT effects**: scanlines, curvature, burn-in, ghosting, jitter, noise,
  bloom and chromatic aberration.
- **Profiles**: built-in looks (Amber, Monochrome Green, IBM VGA, Apple ][,
  Commodore 64 and more) plus your own, saved as TOML and exportable.
- **Color schemes**: 40 of them, including Catppuccin, Dracula, Gruvbox, Nord,
  One Dark, Tokyo Night, Rose Pine, Kanagawa and Solarized.
- **Bundled fonts**: Terminess, Iosevka, Departure Mono, PetMe, Fixedsys
  Excelsior and more, with optional ligatures.
- **Tabs and split panes**, driven by a prefix key.
- **Sessions restored** across relaunches: windows, tabs, panes and optionally
  scrollback.
- **Settings window** that applies changes live.
- **Modern terminal features**: scrollback search, clickable hyperlinks,
  prompt-to-prompt navigation, command-finished notifications, inline images
  (Kitty graphics and Sixel), the Kitty keyboard protocol and synchronized
  output.

## Building

Requires Rust 1.100 or newer. On Linux, also install `pkg-config` and the
fontconfig headers (`libfontconfig1-dev` on Debian and Ubuntu,
`fontconfig-devel` on Fedora).

```
cargo run --release -p retty-app     # build and run
cargo build --release -p retty-app   # build target/release/retty
```

A build run from the source tree finds its fonts and shell integration in
`assets/`.

To build release files into `target/package/`:

```
packaging/macos.sh   # .app, .dmg and .tar.gz; needs Xcode
packaging/linux.sh   # .tar.gz, .deb and .rpm; needs nfpm and dpkg-dev
```

To release, bump the version in `Cargo.toml`, commit, and push a
`v<version>` tag. The release workflow checks that they match, then builds and
publishes every file.

## Cleaning

Everything is built under `target/`:

```
cargo clean --profile dev                           # debug builds
cargo clean --release                               # release builds
rm -rf target/package target/aarch64-apple-darwin   # packaging output
cargo clean                                         # all of target/
```
