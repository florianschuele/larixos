# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Run by boot.sh. If the kernel crashes, QEMU exits, the next command fails and
# GDB stops here with an error. If it hangs, boot.sh ends the test.

hbreak kernel_main
continue

# Limine sets the last number to 0 if it supports the requested revision.
if base_revision[2] != 0
    echo Limine does not support the requested protocol revision.\n
    quit 1
end

hbreak arch_halt
continue
if $_hit_bpnum != 2
    echo The kernel did not reach arch_halt.\n
    quit 1
end

echo BOOT PASSED\n
quit 0
