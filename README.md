# Eightbit Studio · Browser edition

Build, edit and play BASIC programmes for Dragon 32, Commodore 64 PAL, BBC Micro Model B, ZX Spectrum and ZX81 in your browser.

[Open Studio](https://eightbitstudio.com/studio/) · [Matching source release](https://github.com/robtyers/eightbit-studio-browser/releases/tag/browser-0.5.3-20261128.1) · [Build guide](docs/browser-edition.md)

## Source and downloads

This repository contains the browser edition and its required shared source. The matching release supplies complete browser-source.tar.gz and mame0289.tar.gz archives, build-receipt.json and SHA256SUMS. Download the MAME archive into .cache/mame-web/ before building Sinclair or BBC emulation. The browser archive also contains pinned XRoar/chips/SDL sources, JavaScript package sources and vendored Rust dependencies. Verified original Apache-2.0 monitor and qualified expanded 32 KiB original Dragon 32 BASIC firmware/source are supplied under ADRs 0056/0057. Built-in Dragon 32 is the default for BASIC and RAM machine code, including browser assembly source builds. Website cartridges are unsupported; use the desktop edition with XRoar and your own supported firmware. The retained 16 KiB development image has its own identity. The source-built original BBC Model B development firmware and its exact receipt are included under ADR 0064.

See docs/browser-edition.md for exact tool versions, build commands, verification and local preview instructions. SOURCE-MANIFEST.json identifies this source snapshot. Each deployed version links to its corresponding tagged release.

## Licences

The browser application is **GPL-3.0-or-later**; see [COPYING](COPYING). Reused Eightbit Studio libraries/components retain [Apache-2.0](LICENSE). Third-party attribution and licence texts remain in [NOTICE.txt](NOTICE.txt), vendor/ and third-party/. MAME retains its original GPL/BSD notices in its separate archive.

This is a curated browser workspace. Its Git history starts with the public source snapshot. Desktop hosts, third-party firmware, credentials and user projects are excluded.
