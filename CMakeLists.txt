# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Builds LarixOS (D22). Once: cmake -B build -G Ninja. Then: cmake --build build,
# and for all automatic checks: cmake --build build --target check.

cmake_minimum_required(VERSION 3.28)

# One build tree makes code for LarixOS and programs for this computer. So the
# compiler is clang for this computer, and the code for LarixOS names its target
# in its options.
set(CMAKE_C_COMPILER clang)
set(CMAKE_ASM_COMPILER clang)

project(LarixOS LANGUAGES C ASM)

# No flags that CMake chooses. All of them are written out here.
set(CMAKE_BUILD_TYPE "")
set(CMAKE_C_FLAGS "")
set(CMAKE_ASM_FLAGS "")
set(CMAKE_EXE_LINKER_FLAGS "")

# The list of compiler commands, for the editor and the static analysis.
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

set(LARIX_ARCH x86_64)
set(LARIX_TARGET --target=x86_64-unknown-none-elf)
set(LARIX_PROGRAMS_DIR ${CMAKE_BINARY_DIR}/programs)

set(LARIX_WARNINGS
    -Wall -Wextra -Wpedantic -Werror
    -Wconversion -Wshadow -Wundef -Wvla
    -Wstrict-prototypes -Wmissing-prototypes)

# File names in the code and in its debugging information start at the top folder
# of the sources, wherever that is on this computer.
set(LARIX_PATHS -ffile-prefix-map=${CMAKE_SOURCE_DIR}/=)

set(LARIX_KERNEL_FLAGS
    # There is no operating system and no C library underneath.
    ${LARIX_TARGET} -std=c17 -ffreestanding ${LARIX_PATHS}
    -O2 -g -fno-omit-frame-pointer ${LARIX_WARNINGS}
    # The kernel is linked at a fixed address in the top 2 GiB.
    -mcmodel=kernel -fno-pic
    # An interrupt would overwrite the red zone below the stack pointer.
    -mno-red-zone
    # Floating-point and vector registers are not set up or saved.
    -mgeneral-regs-only
    # These need support code that the kernel does not have.
    -fno-stack-protector -fno-asynchronous-unwind-tables)

set(LARIX_KERNEL_SCRIPT ${CMAKE_SOURCE_DIR}/kernel/arch/${LARIX_ARCH}/kernel.ld)
set(LARIX_KERNEL_LINK_FLAGS
    ${LARIX_TARGET} -fuse-ld=lld -static -nostdlib -Wl,--fatal-warnings
    -Wl,-z,max-page-size=4096 -Wl,-z,noexecstack -Wl,-T,${LARIX_KERNEL_SCRIPT})

include(cmake/Larix.cmake)

# The font and the logo are converted to C code and then compiled like the rest.
set(LARIX_FONT ${CMAKE_BINARY_DIR}/kernel/font.c)
set(LARIX_LOGO ${CMAKE_BINARY_DIR}/kernel/logo.c)
file(MAKE_DIRECTORY ${CMAKE_BINARY_DIR}/kernel)
add_custom_command(
    OUTPUT ${LARIX_FONT}
    COMMAND ${CMAKE_SOURCE_DIR}/tools/bdf-to-c.py
            ${CMAKE_SOURCE_DIR}/third_party/spleen/spleen-8x16.bdf > ${LARIX_FONT}
    DEPENDS tools/bdf-to-c.py third_party/spleen/spleen-8x16.bdf)
add_custom_command(
    OUTPUT ${LARIX_LOGO}
    COMMAND ${CMAKE_SOURCE_DIR}/tools/logo-to-c.py
            ${CMAKE_SOURCE_DIR}/docs/logo-dark.svg > ${LARIX_LOGO}
    DEPENDS tools/logo-to-c.py docs/logo-dark.svg)

# Everything of the kernel but its main file. The kernels for tests have another
# main file and share the rest.
file(GLOB LARIX_KERNEL_SOURCES CONFIGURE_DEPENDS
    kernel/*.c kernel/boot/*.c
    kernel/arch/${LARIX_ARCH}/*.c kernel/arch/${LARIX_ARCH}/*.S)
list(REMOVE_ITEM LARIX_KERNEL_SOURCES ${CMAKE_SOURCE_DIR}/kernel/main.c)
add_library(kernel_common OBJECT ${LARIX_KERNEL_SOURCES} ${LARIX_FONT} ${LARIX_LOGO})
target_compile_options(kernel_common PRIVATE ${LARIX_KERNEL_FLAGS})
target_include_directories(kernel_common PRIVATE kernel/include)
# Only the hand-over from the boot loader may use the header of Limine.
set_source_files_properties(kernel/boot/limine.c PROPERTIES
    COMPILE_OPTIONS "-isystem;${CMAKE_SOURCE_DIR}/third_party/limine")

larix_kernel(larix kernel/main.c OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR})
set(LARIX_KERNEL $<TARGET_FILE:kernel_larix>)

# The boot loader is downloaded once and checked against this checksum. It stays in
# downloads/, so that a new build tree does not download it again.
set(LIMINE_VERSION 12.12.0)
set(LIMINE_SHA256 112c67884dcd7c9d3c2305fa039776915ac1bd7d3eb971cb3e744ebb9218ad30)
set(LIMINE_ARCHIVE ${CMAKE_SOURCE_DIR}/downloads/limine-${LIMINE_VERSION}.tar.xz)
set(LARIX_LIMINE_EFI ${CMAKE_BINARY_DIR}/limine/BOOTX64.EFI)
set(LARIX_LIMINE_CONF ${CMAKE_SOURCE_DIR}/kernel/boot/limine.conf)
if(NOT EXISTS ${LIMINE_ARCHIVE})
    file(DOWNLOAD
        https://github.com/Limine-Bootloader/Limine/releases/download/v${LIMINE_VERSION}/limine-binary.tar.xz
        ${LIMINE_ARCHIVE}
        EXPECTED_HASH SHA256=${LIMINE_SHA256})
endif()
file(MAKE_DIRECTORY ${CMAKE_BINARY_DIR}/limine)
add_custom_command(
    OUTPUT ${LARIX_LIMINE_EFI}
    COMMAND tar -xJf ${LIMINE_ARCHIVE} -C ${CMAKE_BINARY_DIR}/limine --strip-components=1 -m
            limine-binary/BOOTX64.EFI
    DEPENDS ${LIMINE_ARCHIVE})

# Programs in Rust. Cargo itself knows which files have changed, so it runs with
# every build. A program is copied only if it is another one than before, and only
# then are the images with it made again. Cargo builds in build/cargo of the source
# tree, whatever the build tree is (.cargo/config.toml).
find_program(CARGO cargo HINTS $ENV{HOME}/.cargo/bin REQUIRED)
set(LARIX_RUST_PROGRAMS
    hello keys hardware echo supervisor keyboard pci disk files calculator asker fragile
    tester blocks reader keeper copier breaker reopener pipes piper console liner launcher
    teller shell cat ls grep cp rm mv mkdir rmdir shutdown ps kill top display pointer grower windows painter-a painter-b shaker terminal mark form clock today desktop
    browser editor processes
    scripter endless relay chain)
set(rust_copies "")
set(rust_files "")
foreach(program ${LARIX_RUST_PROGRAMS})
    list(APPEND rust_files ${LARIX_PROGRAMS_DIR}/${program})
    list(APPEND rust_copies COMMAND ${CMAKE_COMMAND} -E copy_if_different
        ${CMAKE_SOURCE_DIR}/build/cargo/x86_64-unknown-none/release/${program}
        ${LARIX_PROGRAMS_DIR}/${program})
endforeach()
# The C library is written in Rust too (D13). Cargo builds this part of it.
set(rust_c_library ${CMAKE_BINARY_DIR}/lib/libc-rust.a)
list(APPEND rust_files ${rust_c_library})
list(APPEND rust_copies COMMAND ${CMAKE_COMMAND} -E copy_if_different
    ${CMAKE_SOURCE_DIR}/build/cargo/x86_64-unknown-none/release/libc.a ${rust_c_library})
file(MAKE_DIRECTORY ${LARIX_PROGRAMS_DIR} ${CMAKE_BINARY_DIR}/test-kernels
    ${CMAKE_BINARY_DIR}/lib)
add_custom_target(rust_programs ALL
    COMMAND ${CARGO} build --release --locked --quiet
    ${rust_copies}
    BYPRODUCTS ${rust_files}
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}
    COMMENT "Building the Rust programs")

# The one C file of the C library takes the arguments of printf apart, which Rust
# cannot do. Programs in C are linked to the file that holds both parts.
set(LARIX_C_LIBRARY ${CMAKE_BINARY_DIR}/lib/libc.a)
add_library(c_variadic OBJECT lib/c/variadic.c)
target_compile_options(c_variadic PRIVATE
    ${LARIX_TARGET} -std=c17 -ffreestanding -O2 -g ${LARIX_WARNINGS} ${LARIX_PATHS}
    -fno-pic -fno-stack-protector -fno-asynchronous-unwind-tables)
target_include_directories(c_variadic PRIVATE lib/c/include)
add_custom_command(
    OUTPUT ${LARIX_C_LIBRARY}
    COMMAND ${CMAKE_COMMAND} -E copy ${rust_c_library} ${LARIX_C_LIBRARY}
    COMMAND llvm-ar rs ${LARIX_C_LIBRARY} $<TARGET_OBJECTS:c_variadic>
    DEPENDS ${rust_c_library} c_variadic $<TARGET_OBJECTS:c_variadic>
    COMMAND_EXPAND_LISTS)
add_custom_target(c_library DEPENDS ${LARIX_C_LIBRARY})

# UEFI firmware for QEMU. It stores its settings in the second file, so each build
# tree uses its own copy.
set(OVMF_CODE /usr/share/OVMF/OVMF_CODE_4M.fd)
set(OVMF_VARS /usr/share/OVMF/OVMF_VARS_4M.fd)
set(LARIX_UEFI_VARS ${CMAKE_BINARY_DIR}/uefi-vars.fd)
add_custom_command(
    OUTPUT ${LARIX_UEFI_VARS}
    COMMAND ${CMAKE_COMMAND} -E copy ${OVMF_VARS} ${LARIX_UEFI_VARS}
    DEPENDS ${OVMF_VARS})

# A second disk for the virtual machine, with a file system, a few files, and the
# programs that are started from the disk. The first one only holds what the boot
# loader reads.
set(LARIX_DATA_DISK ${CMAKE_BINARY_DIR}/data.img)
set(LARIX_PROGRAMS_ON_DISK
    ${LARIX_PROGRAMS_DIR}/teller ${LARIX_PROGRAMS_DIR}/shell ${LARIX_PROGRAMS_DIR}/cat
    ${LARIX_PROGRAMS_DIR}/ls ${LARIX_PROGRAMS_DIR}/grep
    ${LARIX_PROGRAMS_DIR}/endless ${LARIX_PROGRAMS_DIR}/cdemo ${LARIX_PROGRAMS_DIR}/cp
    ${LARIX_PROGRAMS_DIR}/rm ${LARIX_PROGRAMS_DIR}/mkdir ${LARIX_PROGRAMS_DIR}/rmdir
    ${LARIX_PROGRAMS_DIR}/shutdown ${LARIX_PROGRAMS_DIR}/ps ${LARIX_PROGRAMS_DIR}/kill
    ${LARIX_PROGRAMS_DIR}/top ${LARIX_PROGRAMS_DIR}/mv ${LARIX_PROGRAMS_DIR}/terminal
    ${LARIX_PROGRAMS_DIR}/mark ${LARIX_PROGRAMS_DIR}/browser ${LARIX_PROGRAMS_DIR}/editor
    ${LARIX_PROGRAMS_DIR}/processes)
add_custom_command(
    OUTPUT ${LARIX_DATA_DISK}
    COMMAND ${CMAKE_SOURCE_DIR}/tools/make-data-disk.py ${LARIX_DATA_DISK}
            ${LARIX_PROGRAMS_ON_DISK}
    DEPENDS tools/make-data-disk.py tests/script ${LARIX_PROGRAMS_ON_DISK})
add_custom_target(machine_files ALL DEPENDS ${LARIX_UEFI_VARS} ${LARIX_DATA_DISK})

# With -snapshot, QEMU only reads the files and forgets everything that is written.
# Several virtual machines can therefore use them at the same time.
set(LARIX_QEMU
    qemu-system-x86_64 -machine q35 -m 256M -nic none -no-reboot -snapshot
    -drive if=pflash,format=raw,readonly=on,file=${OVMF_CODE}
    -drive if=pflash,format=raw,file=${LARIX_UEFI_VARS}
    -drive if=none,id=data,format=raw,file=${LARIX_DATA_DISK}
    -device virtio-blk-pci,drive=data,disable-legacy=on)

# A file that is a setting: an image with it shows all text in the fixed font,
# which the tests can read from a picture of the screen.
file(WRITE ${LARIX_PROGRAMS_DIR}/fixed-font "All text is in the fixed font.\n")

# The image that people start. After the start, the desktop appears (D16). The
# programs that it starts are on the second disk.
larix_image(larixos PROGRAMS
    supervisor keyboard display windows console clock pci disk files pipes hardware hello
    desktop)

enable_testing()
add_subdirectory(tests)

# Everything that the checks need, so that "cmake --build build" builds it all.
get_property(larix_images GLOBAL PROPERTY LARIX_IMAGES)
add_custom_target(images ALL DEPENDS ${larix_images})

# Starts the image in QEMU. The serial port is connected to the terminal. The
# virtual machine has this many CPU cores: cmake -B build -DLARIX_CORES=4 changes it.
set(LARIX_CORES 2 CACHE STRING "CPU cores of the virtual machine that the target run starts")
larix_run(run larixos CORES ${LARIX_CORES})
# Shows a crash report: starts a kernel that crashes on purpose.
larix_run(crash test-kernels/page-fault)
# Shows several programs at once, one of which does something forbidden.
larix_run(demo programs)

# Starts QEMU paused and lets the debugger stop at the first kernel line. setsid
# keeps Ctrl+C in the debugger from ending QEMU. Serial output appears between the
# output of the debugger.
list(JOIN LARIX_QEMU " " qemu_line)
add_custom_target(debug
    COMMAND sh -c "setsid ${qemu_line} -drive format=raw,file=${CMAKE_BINARY_DIR}/larixos.img \
-serial file:/dev/stdout -S -gdb tcp:127.0.0.1:1234 & \
gdb -q -x ${CMAKE_SOURCE_DIR}/tools/debug.gdb $<TARGET_FILE:kernel_larix>; kill $! 2>/dev/null || true"
    DEPENDS image_larixos machine_files
    # The debugger finds the sources from the top folder.
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}
    USES_TERMINAL VERBATIM)

# Reports the size of the kernel.
add_custom_target(size
    COMMAND ${CMAKE_SOURCE_DIR}/tools/kernel-size.py ${LARIX_KERNEL}
    DEPENDS kernel_larix
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR})

# All automatic checks. The same command runs on every push. The test that runs
# for an hour is left out.
include(ProcessorCount)
ProcessorCount(processors)
add_custom_target(check
    COMMAND ${CMAKE_CTEST_COMMAND} --test-dir ${CMAKE_BINARY_DIR} --output-on-failure
            --parallel ${processors} --label-exclude endurance
    COMMAND ${CMAKE_COMMAND} -E cat ${CMAKE_BINARY_DIR}/measurements.log
    COMMAND ${CMAKE_SOURCE_DIR}/tools/kernel-size.py ${LARIX_KERNEL}
    DEPENDS images machine_files rust_programs unit_tests
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}
    USES_TERMINAL)
