# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0

ARCH  := x86_64
BUILD := build

CC := clang
LD := ld.lld

# The installer of Rust puts it here, but only new terminals find it on their own.
CARGO := $(or $(shell command -v cargo),$(HOME)/.cargo/bin/cargo)

KERNEL        := $(BUILD)/larix.elf
KERNEL_SCRIPT := kernel/arch/$(ARCH)/kernel.ld
KERNEL_SRC    := $(wildcard kernel/*.c kernel/boot/*.c kernel/arch/$(ARCH)/*.c)
KERNEL_ASM    := $(wildcard kernel/arch/$(ARCH)/*.S)
KERNEL_OBJ    := $(KERNEL_SRC:%.c=$(BUILD)/%.o) $(KERNEL_ASM:%.S=$(BUILD)/%.o) \
                 $(BUILD)/kernel/font.o $(BUILD)/kernel/logo.o
FONT          := third_party/spleen/spleen-8x16.bdf
LOGO          := docs/logo-dark.svg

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

# Only the hand-over from the boot loader may use the header of Limine.
LIMINE_INCLUDE := -isystem third_party/limine
$(BUILD)/kernel/boot/limine.o: KERNEL_CFLAGS += $(LIMINE_INCLUDE)

KERNEL_LDFLAGS := -static -nostdlib --fatal-warnings \
                  -z max-page-size=4096 -z noexecstack -T $(KERNEL_SCRIPT)

# The boot loader is downloaded once and checked against this checksum.
LIMINE_VERSION := 12.12.0
LIMINE_SHA256  := 112c67884dcd7c9d3c2305fa039776915ac1bd7d3eb971cb3e744ebb9218ad30
LIMINE_URL     := https://github.com/Limine-Bootloader/Limine/releases/download/v$(LIMINE_VERSION)/limine-binary.tar.xz
LIMINE_ARCHIVE := downloads/limine-$(LIMINE_VERSION).tar.xz
LIMINE_EFI     := $(BUILD)/limine/BOOTX64.EFI
LIMINE_CONF    := kernel/boot/limine.conf

IMAGE := $(BUILD)/larixos.img

# UEFI firmware for QEMU. It stores its settings in the second file, so each
# build uses its own copy.
OVMF_CODE := /usr/share/OVMF/OVMF_CODE_4M.fd
OVMF_VARS := /usr/share/OVMF/OVMF_VARS_4M.fd
UEFI_VARS := $(BUILD)/uefi-vars.fd
DATA_DISK := $(BUILD)/data.img

# With -snapshot, QEMU only reads the files and forgets everything that is written.
# Several virtual machines can therefore use them at the same time.
QEMU       := qemu-system-x86_64
QEMU_FLAGS := -machine q35 -m 256M -nic none -no-reboot -snapshot \
              -drive if=pflash,format=raw,readonly=on,file=$(OVMF_CODE) \
              -drive if=pflash,format=raw,file=$(UEFI_VARS) \
              -drive if=none,id=data,format=raw,file=$(DATA_DISK) \
              -device virtio-blk-pci,drive=data,disable-legacy=on
QEMU_DISK  := -drive format=raw,file=

.PHONY: all run crash debug check rules lint rust-lint unit-test rust-test demo boot-test kernel-test program-test supervisor-test restart-test disk-test files-test kept-test broken-drivers-test broken-files-test pipes-test console-test start-test priority-test lending-test interface-test speed-test blocked-test endurance-test size clean distclean
.DELETE_ON_ERROR:

all: $(IMAGE)

# Programs in Rust. Cargo itself knows which files have changed. The + lets it share
# the parallel jobs of make.
HOST_TARGET   := $(shell uname -m)-unknown-linux-gnu
RUST_PROGRAMS := hello keys hardware echo supervisor keyboard pci disk files calculator asker fragile tester blocks reader keeper copier breaker reopener pipes piper console liner launcher teller
RUST_FILES    := Cargo.toml Cargo.lock rust-toolchain.toml .cargo/config.toml \
                 $(shell find drivers lib programs services tests/programs tools/interface -name '*.rs' -o -name Cargo.toml) \
                 $(wildcard interfaces/*.larix tests/interfaces/*.larix)

$(RUST_PROGRAMS:%=$(BUILD)/programs/%) &: $(RUST_FILES)
	@mkdir -p $(BUILD)/programs
	+$(CARGO) build --release --locked --quiet
	cp $(RUST_PROGRAMS:%=$(BUILD)/cargo/x86_64-unknown-none/release/%) $(BUILD)/programs/
	@touch $(RUST_PROGRAMS:%=$(BUILD)/programs/%)

# Starts the image in QEMU. The serial port is connected to the terminal.
run: $(IMAGE) $(UEFI_VARS)
	$(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$(IMAGE) -serial stdio

# Shows a crash report: starts a kernel that crashes on purpose.
crash: $(BUILD)/test-kernels/page-fault.img $(UEFI_VARS)
	$(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$< -serial stdio

# Shows several programs at once, one of which does something forbidden.
demo: $(BUILD)/programs.img $(UEFI_VARS)
	$(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$< -serial stdio

# Starts QEMU paused and lets the debugger stop at the first kernel line.
# setsid keeps Ctrl+C in the debugger from ending QEMU. Serial output appears
# between the output of the debugger.
debug: $(IMAGE) $(UEFI_VARS)
	@setsid $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$(IMAGE) -serial file:/dev/stdout -S -gdb tcp:127.0.0.1:1234 & \
	gdb -q -x tools/debug.gdb $(KERNEL); \
	kill $$! 2>/dev/null || true

# All automatic checks. The same command runs on every push.
check: rules lint rust-lint unit-test rust-test boot-test kernel-test program-test supervisor-test restart-test disk-test files-test kept-test broken-drivers-test broken-files-test pipes-test console-test start-test priority-test lending-test interface-test speed-test blocked-test size

rules:
	@tools/check-rules.sh

# One run for each file: clang-tidy 18 reports errors that do not exist if it
# checks several files at once.
lint:
	@printf '%s\n' $(KERNEL_SRC) | xargs -P "$$(nproc)" -I FILE \
	    clang-tidy --quiet FILE -- $(KERNEL_CFLAGS) $(LIMINE_INCLUDE)
	@echo "static analysis: passed"

rust-lint:
	+@$(CARGO) fmt --all --check
	+@$(CARGO) clippy --release --locked --quiet -- -D warnings
	+@$(CARGO) clippy --package interface-tool --target $(HOST_TARGET) --locked --quiet -- -D warnings
	@echo "static analysis of Rust: passed"

# Run on this computer, not on LarixOS.
rust-test:
	+@$(CARGO) test --package larix --package keyboard --package ext2 --package interface-tool --lib --target $(HOST_TARGET) --locked --quiet >$(BUILD)/rust-test.log 2>&1 || \
	    { cat $(BUILD)/rust-test.log; exit 1; }
	@echo "Rust tests: passed"

# Kernel code that needs no hardware is tested as a normal program, with checks
# for memory errors and undefined behaviour.
TEST_CFLAGS := -std=c17 -g $(WARNINGS) -Ikernel/include \
               -fsanitize=address,undefined -fno-sanitize-recover=all

UNIT_TESTS := $(addprefix $(BUILD)/tests/,kprintf_test screen_test welcome_test acpi_test pages_test heap_test elf_test)

unit-test: $(UNIT_TESTS)
	@for test in $^; do $$test || exit 1; done

$(BUILD)/tests/kprintf_test: tests/kprintf_test.c kernel/kprintf.c
$(BUILD)/tests/screen_test: tests/screen_test.c kernel/screen.c $(BUILD)/kernel/font.c
$(BUILD)/tests/welcome_test: tests/welcome_test.c kernel/welcome.c kernel/screen.c $(BUILD)/kernel/font.c $(BUILD)/kernel/logo.c
$(BUILD)/tests/pages_test: tests/pages_test.c kernel/pages.c
$(BUILD)/tests/heap_test: tests/heap_test.c kernel/heap.c kernel/pages.c
$(BUILD)/tests/elf_test: tests/elf_test.c kernel/elf.c
$(BUILD)/tests/acpi_test: tests/acpi_test.c kernel/acpi.c kernel/arch/$(ARCH)/madt.c kernel/arch/$(ARCH)/fadt.c
$(BUILD)/tests/acpi_test: TEST_CFLAGS += -Ikernel/arch/$(ARCH)

$(UNIT_TESTS): $(wildcard kernel/include/*.h) Makefile
	@mkdir -p $(@D)
	$(CC) $(TEST_CFLAGS) -o $@ $(filter %.c,$^)

boot-test: $(IMAGE) $(UEFI_VARS)
	@tests/boot.sh tests/expected/boot $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$(IMAGE)

# Kernels with another file in place of kernel/main.c. Most of them crash on
# purpose, one for each kind of crash in tests/crash.c.
CRASHES      := divide page-fault twice broken-stack stack-overflow thread-overflow write-code \
                run-data
TEST_KERNELS := $(CRASHES) registers memory threads preemption waiting user leaks
KERNEL_TESTS := $(TEST_KERNELS:%=kernel-test-%)

.PHONY: $(KERNEL_TESTS)
.SECONDARY: $(TEST_KERNELS:%=$(BUILD)/test-kernels/%.o) $(TEST_KERNELS:%=$(BUILD)/test-kernels/%.elf)

kernel-test: $(KERNEL_TESTS)

# Allocates and frees memory at random for one hour. Not part of "make check".
endurance-test: $(BUILD)/test-kernels/memory-hour.img $(UEFI_VARS)
	@BOOT_TIMEOUT=4500 tests/boot.sh tests/expected/memory $(BUILD)/test-kernels/memory-hour.elf \
	    $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(KERNEL_TESTS): kernel-test-%: $(BUILD)/test-kernels/%.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/$* $(BUILD)/test-kernels/$*.elf $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(CRASHES:%=$(BUILD)/test-kernels/%.o): $(BUILD)/test-kernels/%.o: tests/crash.c
$(BUILD)/test-kernels/registers.o: tests/registers.c
$(BUILD)/test-kernels/threads.o: tests/threads.c
$(BUILD)/test-kernels/preemption.o: tests/preemption.c
$(BUILD)/test-kernels/waiting.o: tests/waiting.c
$(BUILD)/test-kernels/user.o: tests/user.c
$(BUILD)/test-kernels/leaks.o: tests/leaks.c
$(BUILD)/test-kernels/memory.o $(BUILD)/test-kernels/memory-hour.o: tests/memory.c
$(BUILD)/test-kernels/memory.o: KERNEL_CFLAGS += -DSECONDS=3
$(BUILD)/test-kernels/memory-hour.o: KERNEL_CFLAGS += -DSECONDS=3600

$(BUILD)/test-kernels/%.o: $(wildcard kernel/include/*.h) Makefile
	@mkdir -p $(@D)
	$(CC) $(KERNEL_CFLAGS) -DCRASH_$(subst -,_,$*) -c -o $@ $(filter %.c,$^)

$(BUILD)/test-kernels/%.elf: $(BUILD)/test-kernels/%.o $(filter-out $(BUILD)/kernel/main.o,$(KERNEL_OBJ)) $(KERNEL_SCRIPT)
	$(LD) $(KERNEL_LDFLAGS) -o $@ $(filter %.o,$^)

$(BUILD)/test-kernels/%.img: $(BUILD)/test-kernels/%.elf $(LIMINE_EFI) $(LIMINE_CONF) tools/make-image.sh
	tools/make-image.sh $@ $< $(LIMINE_EFI) $(LIMINE_CONF)

# Programs for tests. They run on the normal kernel, which starts only the first one.
# That one starts the others. Two of them cannot start: "nowhere" has an impossible
# start address, and "broken" is no program at all.
PROGRAMS := $(addprefix $(BUILD)/programs/,starter math1 math2 count spy rights \
              ender devices ping victim crowd1 crowd2 crowd3 nowhere broken echo)

PROGRAM_CFLAGS := --target=x86_64-unknown-none-elf -std=c17 -ffreestanding -O2 -g \
                  $(WARNINGS) -fno-pic -fno-stack-protector \
                  -fno-asynchronous-unwind-tables -Ikernel/include

program-test: $(BUILD)/programs.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/programs $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

# The supervisor as the first program. It starts programs that end in different ways,
# and two files that cannot start.
SUPERVISOR_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor hello count spy nowhere broken)

supervisor-test: $(BUILD)/supervisor.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/supervisor $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/supervisor.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(SUPERVISOR_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(SUPERVISOR_PROGRAMS)

# A service that crashes and hangs on request, and a program that keeps using it.
RESTART_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor fragile tester)

restart-test: $(BUILD)/restart.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/restart $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/restart.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(RESTART_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(RESTART_PROGRAMS)

# The disk driver, and a program that writes blocks and reads them back.
DISK_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor pci disk blocks)

disk-test: $(BUILD)/disk.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/disk $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/disk.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(DISK_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(DISK_PROGRAMS)

# The file service, and a program that reads files and directories through it.
FILES_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor pci disk files reader)

files-test: $(BUILD)/files.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/files $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/files.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(FILES_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(FILES_PROGRAMS)

# A file that is written before a restart of the machine has the same content after
# it. The machine starts twice with a disk that keeps what is written, and a tool that
# we have not written checks the disk afterwards. The disk and the settings of the
# firmware are copies, because other tests read the originals at the same time.
KEPT_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor pci disk files keeper)
KEPT_DISK     := $(BUILD)/kept-data.img
KEPT_VARS     := $(BUILD)/kept-vars.fd
KEPT_FLAGS    := $(subst $(UEFI_VARS),$(KEPT_VARS),$(subst $(DATA_DISK),$(KEPT_DISK),$(filter-out -snapshot,$(QEMU_FLAGS))))

kept-test: $(BUILD)/kept.img $(UEFI_VARS)
	@cp $(DATA_DISK) $(KEPT_DISK)
	@cp $(UEFI_VARS) $(KEPT_VARS)
	@tests/boot.sh tests/expected/kept-before $(KERNEL) $(QEMU) $(KEPT_FLAGS) -drive format=raw,snapshot=on,file=$<
	@tests/boot.sh tests/expected/kept-after $(KERNEL) $(QEMU) $(KEPT_FLAGS) -drive format=raw,snapshot=on,file=$<
	@PATH=$$PATH:/usr/sbin:/sbin e2fsck -f -n $(KEPT_DISK) >$(BUILD)/kept-check.log 2>&1 || \
	    { echo "kept test: FAILED, the disk has errors"; cat $(BUILD)/kept-check.log; exit 1; }
	@echo "kept test: passed, the disk has no errors"

$(BUILD)/kept.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(KEPT_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(KEPT_PROGRAMS)

# Ending drivers during work does not stop the work from finishing correctly. One
# program copies a file again and again, another one asks the supervisor to end the
# disk driver, the bus driver and the keyboard driver meanwhile. Keys that are typed
# afterwards still arrive. The disk keeps what is written, so that a tool that we
# have not written can check it afterwards.
BROKEN_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor pci disk files keyboard keys copier breaker)
BROKEN_DISK     := $(BUILD)/broken-data.img
BROKEN_VARS     := $(BUILD)/broken-vars.fd
BROKEN_FLAGS    := $(subst $(UEFI_VARS),$(BROKEN_VARS),$(subst $(DATA_DISK),$(BROKEN_DISK),$(filter-out -snapshot,$(QEMU_FLAGS))))

broken-drivers-test: $(BUILD)/broken-drivers.img $(UEFI_VARS)
	@cp $(DATA_DISK) $(BROKEN_DISK)
	@cp $(UEFI_VARS) $(BROKEN_VARS)
	@tests/boot.sh tests/expected/broken-drivers $(KERNEL) $(QEMU) $(BROKEN_FLAGS) -drive format=raw,snapshot=on,file=$<
	@PATH=$$PATH:/usr/sbin:/sbin e2fsck -f -n $(BROKEN_DISK) >$(BUILD)/broken-check.log 2>&1 || \
	    { echo "broken-drivers test: FAILED, the disk has errors"; cat $(BUILD)/broken-check.log; exit 1; }
	@echo "broken-drivers test: passed, the disk has no errors"

$(BUILD)/broken-drivers.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(BROKEN_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(BROKEN_PROGRAMS)

# When the file service is ended, it forgets which files are open. A program finds
# that its handles stand for nothing, opens its files again and goes on.
REOPEN_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor pci disk files reopener)

broken-files-test: $(BUILD)/broken-files.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/broken-files $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/broken-files.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(REOPEN_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(REOPEN_PROGRAMS)

# The pipe service, and a program that sends bytes through pipes.
PIPES_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor pipes piper)

pipes-test: $(BUILD)/pipes.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/pipes $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/pipes.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(PIPES_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(PIPES_PROGRAMS)

# The console, and a program that reads typed lines from it and writes to it.
CONSOLE_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor keyboard console liner)

console-test: $(BUILD)/console.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/console $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/console.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(CONSOLE_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(CONSOLE_PROGRAMS)

# A program that starts another one from the disk, with arguments and with its
# input and output.
START_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor pci disk files keyboard console launcher)

start-test: $(BUILD)/start.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/start $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/start.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(START_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(START_PROGRAMS)

# A service and a program that talk through code generated from a description.
INTERFACE_PROGRAMS := $(addprefix $(BUILD)/programs/,starter calculator asker)

interface-test: $(BUILD)/interface.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/interface $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/interface.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(INTERFACE_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(INTERFACE_PROGRAMS)

# Programs that give their children other priorities than their own, and check which
# of them run when. Each one needs the machine for itself, because it has the highest
# priority and measures times.
PRIORITY_PROGRAMS := $(addprefix $(BUILD)/programs/,starter urgency)
LENDING_PROGRAMS  := $(addprefix $(BUILD)/programs/,starter lending)

priority-test: $(BUILD)/priority.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/priority $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/priority.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(PRIORITY_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(PRIORITY_PROGRAMS)

lending-test: $(BUILD)/lending.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/lending $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/lending.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(LENDING_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(LENDING_PROGRAMS)

# How long messages take, and for how long the kernel blocks interrupts. Each one is
# measured without other programs.
SPEED_PROGRAMS := $(addprefix $(BUILD)/programs/,starter speed echo)
BLOCKED_PROGRAMS := $(addprefix $(BUILD)/programs/,starter blocked echo)

speed-test: $(BUILD)/speed.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/speed $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

blocked-test: $(BUILD)/blocked.img $(UEFI_VARS)
	@tests/boot.sh tests/expected/blocked $(KERNEL) $(QEMU) $(QEMU_FLAGS) $(QEMU_DISK)$<

$(BUILD)/blocked.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(BLOCKED_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(BLOCKED_PROGRAMS)

$(BUILD)/speed.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(SPEED_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(SPEED_PROGRAMS)

$(BUILD)/test-kernels/leaks.img: $(BUILD)/test-kernels/leaks.elf $(LIMINE_EFI) $(LIMINE_CONF) $(PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $< $(LIMINE_EFI) $(LIMINE_CONF) $(PROGRAMS)

$(BUILD)/programs.img: $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(PROGRAMS)

$(addprefix $(BUILD)/programs/,starter count spy rights ender devices ping victim urgency lending speed blocked): $(BUILD)/programs/%: tests/programs/%.c
$(addprefix $(BUILD)/programs/crowd,1 2 3): tests/programs/crowd.c
$(BUILD)/programs/starter: kernel/elf.c
$(BUILD)/programs/math1 $(BUILD)/programs/math2: tests/programs/math.c
$(BUILD)/programs/nowhere: tests/programs/count.c
$(BUILD)/programs/nowhere: PROGRAM_CFLAGS += -Wl,-e,0x8000000000000000
$(BUILD)/programs/math1: PROGRAM_CFLAGS += -DSEED=1 -DNAME='"math1"'
$(BUILD)/programs/math2: PROGRAM_CFLAGS += -DSEED=2 -DNAME='"math2"'

$(filter-out %/broken %/echo,$(PROGRAMS)) $(BUILD)/programs/speed $(BUILD)/programs/blocked $(BUILD)/programs/urgency $(BUILD)/programs/lending: tests/programs/start.c tests/programs/larix.h $(wildcard kernel/include/*.h) Makefile
	@mkdir -p $(@D)
	$(CC) $(PROGRAM_CFLAGS) -fuse-ld=lld -nostdlib -static -Wl,-z,max-page-size=4096 -Wl,-z,noexecstack -Wl,--strip-debug -o $@ $(filter %.c,$^)

$(BUILD)/programs/broken: Makefile
	@mkdir -p $(@D)
	echo "This is only text." > $@

size: $(KERNEL)
	@tools/kernel-size.sh $(KERNEL)

$(KERNEL): $(KERNEL_OBJ) $(KERNEL_SCRIPT) Makefile
	$(LD) $(KERNEL_LDFLAGS) -o $@ $(KERNEL_OBJ)

# -MMD and -MP record which headers each file uses, so that changing a header
# rebuilds the right files.
$(BUILD)/%.o: %.c Makefile
	@mkdir -p $(@D)
	$(CC) $(KERNEL_CFLAGS) -MMD -MP -c -o $@ $<

$(BUILD)/%.o: %.S Makefile
	@mkdir -p $(@D)
	$(CC) $(KERNEL_CFLAGS) -MMD -MP -c -o $@ $<

$(LIMINE_ARCHIVE):
	@mkdir -p $(@D)
	curl -fsSL -o $@ $(LIMINE_URL)
	echo "$(LIMINE_SHA256)  $@" | sha256sum -c -

$(LIMINE_EFI): $(LIMINE_ARCHIVE)
	@mkdir -p $(@D)
	tar -xJf $< -C $(@D) --strip-components=1 -m limine-binary/BOOTX64.EFI

IMAGE_PROGRAMS := $(addprefix $(BUILD)/programs/,supervisor keyboard keys pci disk files \
                    hardware hello)

$(IMAGE): $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(IMAGE_PROGRAMS) tools/make-image.sh
	tools/make-image.sh $@ $(KERNEL) $(LIMINE_EFI) $(LIMINE_CONF) $(IMAGE_PROGRAMS)

# Everything that starts QEMU needs both files, so the second one is made with the
# first one.
$(UEFI_VARS): $(OVMF_VARS) | $(DATA_DISK)
	@mkdir -p $(@D)
	cp $< $@

# A second disk for the virtual machine, with a file system, a few files, and the
# programs that are started from the disk. The first one only holds what the boot
# loader reads.
DISK_PROGRAMS_IN_BIN := $(addprefix $(BUILD)/programs/,teller)

$(DATA_DISK): tools/make-data-disk.sh $(DISK_PROGRAMS_IN_BIN)
	@mkdir -p $(@D)
	tools/make-data-disk.sh $@ $(DISK_PROGRAMS_IN_BIN)

# The font and the logo are converted to C code and then compiled like the rest.
$(BUILD)/kernel/font.c: $(FONT) tools/bdf-to-c.awk
	@mkdir -p $(@D)
	awk -f tools/bdf-to-c.awk $(FONT) > $@

$(BUILD)/kernel/logo.c: $(LOGO) tools/logo-to-c.awk
	@mkdir -p $(@D)
	awk -f tools/logo-to-c.awk $(LOGO) > $@

$(BUILD)/kernel/font.o $(BUILD)/kernel/logo.o: %.o: %.c Makefile
	$(CC) $(KERNEL_CFLAGS) -MMD -MP -c -o $@ $<

clean:
	rm -rf $(BUILD)

# Also removes the downloaded boot loader.
distclean: clean
	rm -rf downloads

-include $(KERNEL_OBJ:.o=.d)
