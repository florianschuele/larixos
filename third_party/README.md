# Third-party code

This file lists all code from other projects that is part of LarixOS or its disk image.

| Component | Version | Licence | Location | Changes |
|---|---|---|---|---|
| [Limine](https://github.com/Limine-Bootloader/Limine) boot loader | 12.12.0 | BSD-2-Clause, parts under 0BSD and MIT | Downloaded by the build, not in this repository | none |
| [Limine boot protocol](https://github.com/Limine-Bootloader/limine-protocol) header | commit `877c2d4c`, as used by Limine 12.12.0 | 0BSD | `third_party/limine/` | none |
| [Spleen](https://github.com/fcambus/spleen) 8x16 font | 2.3.0 | BSD-2-Clause | `third_party/spleen/` | none. The build converts the ASCII characters to C |
| [Go Regular](https://go.googlesource.com/image/+/refs/heads/master/font/gofont/ttfs/) font, by Bigelow & Holmes | 2.010 | BSD-3-Clause | `third_party/go-font/` | none. The file is a part of every program that draws text with outlines |

## Rules

- Accepted licences: Apache-2.0, MIT, BSD, ISC and 0BSD.
- MPL-2.0 needs a decision for each case. The affected files stay under MPL-2.0.
- GPL and LGPL code is not copied or translated into the kernel or the base system.
- Every component keeps its original copyright and licence notices.
- A disk image that is passed on must come with the `LICENSE` and `3RDPARTY.md` files of the Limine release, with `third_party/spleen/LICENSE` and with `third_party/go-font/LICENSE`.
- Every component is added to this table in the same commit that adds the code.

Build and test tools such as QEMU and GDB are not part of LarixOS and are not listed here.
