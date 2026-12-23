# SPDX-License-Identifier: Apache-2.0

ARCH  := x86_64
BUILD := build

CC := clang
LD := ld.lld

KERNEL        := $(BUILD)/larix.elf
KERNEL_SCRIPT := kernel/arch/$(ARCH)/kernel.ld
KERNEL_SRC    := $(wildcard kernel/*.c kernel/arch/$(ARCH)/*.c)
KERNEL_OBJ    := $(KERNEL_SRC:%.c=$(BUILD)/%.o)

WARNINGS := -Wall -Wextra -Wpedantic -Werror \
            -Wconversion -Wshadow -Wundef -Wvla \
            -Wstrict-prototypes -Wmissing-prototypes

# There is no operating system and no C library underneath.
KERNEL_CFLAGS := --target=x86_64-unknown-none-elf -std=c17 -ffreestanding \
                 -O2 -g -fno-omit-frame-pointer $(WARNINGS) -Ikernel/include

# The kernel is linked at a fixed address in the top 2 GiB.
KERNEL_CFLAGS += -mcmodel=kernel -fno-pic

# An interrupt would overwrite the red zone below the stack pointer.
KERNEL_CFLAGS += -mno-red-zone

# Floating-point and vector registers are not set up or saved.
KERNEL_CFLAGS += -mgeneral-regs-only

# These need support code that the kernel does not have.
KERNEL_CFLAGS += -fno-stack-protector -fno-asynchronous-unwind-tables

KERNEL_LDFLAGS := -static -nostdlib --fatal-warnings \
                  -z max-page-size=4096 -z noexecstack -T $(KERNEL_SCRIPT)

.PHONY: all clean
all: $(KERNEL)

$(KERNEL): $(KERNEL_OBJ) $(KERNEL_SCRIPT) Makefile
	$(LD) $(KERNEL_LDFLAGS) -o $@ $(KERNEL_OBJ)

# -MMD and -MP record which headers each file uses, so that changing a header
# rebuilds the right files.
$(BUILD)/%.o: %.c Makefile
	@mkdir -p $(@D)
	$(CC) $(KERNEL_CFLAGS) -MMD -MP -c -o $@ $<

clean:
	rm -rf $(BUILD)

-include $(KERNEL_OBJ:.o=.d)
