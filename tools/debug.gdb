# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Connects to the waiting QEMU and stops at the first line of the kernel.

target remote 127.0.0.1:1234

# A normal breakpoint writes into the code, but the kernel is not in memory
# yet. A hardware breakpoint only gives the CPU an address to watch.
hbreak kernel_main
continue
