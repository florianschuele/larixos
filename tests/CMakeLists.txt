# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# The automatic checks: what they need, and the tests themselves.

# --- Checks of the source code -------------------------------------------------

add_test(NAME rules COMMAND ${CMAKE_SOURCE_DIR}/tools/check-rules.py)

file(GLOB kernel_c_files CONFIGURE_DEPENDS
    ${CMAKE_SOURCE_DIR}/kernel/*.c ${CMAKE_SOURCE_DIR}/kernel/boot/*.c
    ${CMAKE_SOURCE_DIR}/kernel/arch/${LARIX_ARCH}/*.c)
add_test(NAME lint
    COMMAND ${CMAKE_SOURCE_DIR}/tools/lint.py ${CMAKE_BINARY_DIR} ${kernel_c_files})

execute_process(COMMAND uname -m OUTPUT_VARIABLE machine OUTPUT_STRIP_TRAILING_WHITESPACE)
set(host_target ${machine}-unknown-linux-gnu)
add_test(NAME rust-format
    COMMAND ${CARGO} fmt --all --check
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR})
add_test(NAME rust-lint
    COMMAND ${CARGO} clippy --release --locked --quiet -- -D warnings
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR})
add_test(NAME rust-lint-tool
    COMMAND ${CARGO} clippy --package interface-tool --target ${host_target} --locked --quiet
            -- -D warnings
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR})
# Run on this computer, not on LarixOS.
add_test(NAME rust-test
    COMMAND ${CARGO} test --package larix --package keyboard --package keymap --package ext2
            --package draw --package interface-tool --lib --target ${host_target} --locked --quiet
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR})

# --- Unit tests ----------------------------------------------------------------

# Kernel code that needs no hardware is tested as a normal program, with checks for
# memory errors and undefined behaviour.
function(larix_unit_test name)
    add_executable(${name} ${ARGN})
    target_compile_options(${name} PRIVATE
        -std=c17 -g ${LARIX_WARNINGS} -fsanitize=address,undefined -fno-sanitize-recover=all)
    target_link_options(${name} PRIVATE -fsanitize=address,undefined)
    target_include_directories(${name} PRIVATE ${CMAKE_SOURCE_DIR}/kernel/include)
    add_test(NAME ${name} COMMAND ${name})
    set_property(GLOBAL APPEND PROPERTY LARIX_UNIT_TESTS ${name})
endfunction()

set(kernel ${CMAKE_SOURCE_DIR}/kernel)
larix_unit_test(kprintf_test kprintf_test.c ${kernel}/kprintf.c)
larix_unit_test(screen_test screen_test.c ${kernel}/screen.c ${LARIX_FONT})
larix_unit_test(welcome_test welcome_test.c ${kernel}/welcome.c ${kernel}/screen.c
    ${LARIX_FONT} ${LARIX_LOGO})
larix_unit_test(acpi_test acpi_test.c ${kernel}/acpi.c
    ${kernel}/arch/${LARIX_ARCH}/madt.c ${kernel}/arch/${LARIX_ARCH}/fadt.c)
target_include_directories(acpi_test PRIVATE ${kernel}/arch/${LARIX_ARCH})
larix_unit_test(pages_test pages_test.c ${kernel}/pages.c)
larix_unit_test(heap_test heap_test.c ${kernel}/heap.c ${kernel}/pages.c)
larix_unit_test(elf_test elf_test.c ${kernel}/elf.c)

# The font and the logo are made in the folder above. This tells CMake so.
set_source_files_properties(${LARIX_FONT} ${LARIX_LOGO} PROPERTIES GENERATED TRUE)
get_property(unit_tests GLOBAL PROPERTY LARIX_UNIT_TESTS)
add_custom_target(unit_tests DEPENDS ${unit_tests})
foreach(test screen_test welcome_test)
    add_dependencies(${test} kernel_common)
endforeach()

# --- Kernels with another file in place of kernel/main.c -------------------------

# Most of them crash on purpose, one for each kind of crash in crash.c.
set(crashes
    divide page-fault twice broken-stack stack-overflow thread-overflow write-code run-data)
foreach(name ${crashes})
    string(REPLACE "-" "_" define ${name})
    larix_kernel(${name} crash.c DEFINES CRASH_${define})
endforeach()
foreach(name registers threads preemption waiting user leaks)
    larix_kernel(${name} ${name}.c)
endforeach()
larix_kernel(memory memory.c DEFINES SECONDS=3)
# Allocates and frees memory at random for one hour.
larix_kernel(memory-hour memory.c DEFINES SECONDS=3600)

# --- Programs in C ---------------------------------------------------------------

# They run on the normal kernel, which starts only the first one. That one starts
# the others.
foreach(name count spy rights ender devices ping victim urgency lending speed blocked)
    larix_c_program(${name} SOURCES programs/start.c programs/${name}.c)
endforeach()
larix_c_program(starter SOURCES programs/start.c programs/starter.c ${kernel}/elf.c)
foreach(number 1 2 3)
    larix_c_program(crowd${number} SOURCES programs/start.c programs/crowd.c)
endforeach()
foreach(number 1 2)
    larix_c_program(math${number} SOURCES programs/start.c programs/math.c
        DEFINES SEED=${number} NAME="math${number}")
endforeach()
# Two files cannot start: "nowhere" has an impossible start address, and "broken"
# is no program at all.
larix_c_program(nowhere SOURCES programs/start.c programs/count.c
    LINK_OPTIONS -Wl,-e,0x8000000000000000)
file(WRITE ${LARIX_PROGRAMS_DIR}/broken "This is only text.\n")

# A program that uses the C library, and nothing of the kernel directly. The shell
# starts it from the disk.
larix_program_with_c_library(cdemo SOURCES programs/cdemo.c)

set(programs
    starter math1 math2 count spy rights ender devices ping victim crowd1 crowd2 crowd3
    nowhere broken echo)

# --- Images and the tests that boot them -------------------------------------------

# The system without windows: the shell at the console of the system, which shows
# its text on the screen. The shell is in the image and on the disk: the boot
# loader loads it for the supervisor, and programs find it on the disk.
larix_image(boot PROGRAMS
    supervisor keyboard display console pci disk files pipes hardware hello shell)
larix_boot_test(boot ALONE)

foreach(name ${crashes} registers memory threads preemption waiting user)
    larix_image(test-kernels/${name} KERNEL ${name})
    larix_boot_test(${name} IMAGE test-kernels/${name} KERNEL ${name})
endforeach()
larix_image(test-kernels/leaks KERNEL leaks PROGRAMS ${programs})
# The programs in it measure times and wait for interrupts of a device.
larix_boot_test(leaks IMAGE test-kernels/leaks KERNEL leaks ALONE)

# Every CPU core runs threads. The same kernel runs with one, two and four cores.
larix_kernel(cores cores.c)
larix_image(test-kernels/cores KERNEL cores)
foreach(count 1 2 4)
    larix_boot_test(cores-${count} IMAGE test-kernels/cores KERNEL cores CORES ${count} ALONE)
endforeach()

# Not a part of the target "check".
larix_image(test-kernels/memory-hour KERNEL memory-hour)
add_test(NAME endurance
    COMMAND ${CMAKE_SOURCE_DIR}/tests/boot.py ${CMAKE_SOURCE_DIR}/tests/expected/memory
            $<TARGET_FILE:kernel_memory-hour> ${LARIX_QEMU}
            -drive format=raw,file=${CMAKE_BINARY_DIR}/test-kernels/memory-hour.img)
set_tests_properties(endurance PROPERTIES
    LABELS endurance ENVIRONMENT BOOT_TIMEOUT=4500 TIMEOUT 5000)

larix_image(programs PROGRAMS ${programs})
larix_boot_test(programs ALONE)

# The supervisor as the first program. It starts programs that end in different
# ways, and two files that cannot start.
larix_image(supervisor PROGRAMS supervisor hello count spy nowhere broken)
larix_boot_test(supervisor ALONE)

# A service that crashes and hangs on request, and a program that keeps using it.
larix_image(restart PROGRAMS supervisor fragile tester)
larix_boot_test(restart ALONE)

# A service that does not answer because it waits for the one below it is not
# ended. The one below is.
larix_image(waiting-service PROGRAMS supervisor fragile relay chain)
larix_boot_test(waiting-service ALONE)

# The disk driver, and a program that writes blocks and reads them back.
larix_image(disk PROGRAMS supervisor pci disk blocks)
larix_boot_test(disk ALONE)

# The file service, and a program that reads files and directories through it.
larix_image(files PROGRAMS supervisor pci disk files reader)
larix_boot_test(files ALONE)

# A file that is written before a restart of the machine has the same content
# after it.
larix_image(kept PROGRAMS supervisor pci disk files keeper)
larix_kept_test(kept kept 1 kept-before kept-after)

# Ending drivers during work does not stop the work from finishing correctly. One
# program copies a file again and again, another one asks the supervisor to end the
# disk driver, the bus driver and the keyboard driver meanwhile. Keys that are typed
# afterwards still arrive.
larix_image(broken-drivers PROGRAMS supervisor pci disk files keyboard keys copier breaker)
larix_kept_test(broken-drivers broken-drivers 1 broken-drivers)

# When the file service is ended, it forgets which files are open. A program finds
# that its handles stand for nothing, opens its files again and goes on.
larix_image(broken-files PROGRAMS supervisor pci disk files reopener)
larix_boot_test(broken-files ALONE)

# The pipe service, and a program that sends bytes through pipes.
larix_image(pipes PROGRAMS supervisor pipes piper)
larix_boot_test(pipes ALONE)

# The console, and a program that reads typed lines from it and writes to it.
larix_image(console PROGRAMS supervisor keyboard console liner)
larix_boot_test(console ALONE)

# A program that starts another one from the disk, with arguments and with its
# input and output.
larix_image(start PROGRAMS supervisor pci disk files keyboard console launcher)
larix_boot_test(start ALONE)

# The shell, started from the disk, carries out the commands in a file: it runs
# programs with arguments, connects them with pipes and sends their output into
# files.
larix_image(shell PROGRAMS supervisor pci disk files pipes keyboard console scripter)
larix_boot_test(shell ALONE)

# Ctrl+D ends the input of a program, Ctrl+C ends the programs that the shell has
# started, and the shell at the console starts again when it has ended.
larix_image(interrupt PROGRAMS supervisor keyboard console pci disk files pipes shell)
larix_boot_test(interrupt ALONE)

# The program "shutdown" asks the supervisor, which ends all programs and switches
# the machine off.
larix_boot_test(shutdown IMAGE interrupt ALONE)

# The driver for the screen: the console draws its text into the memory of the
# screen, and draws it again when the driver has started again.
larix_image(display PROGRAMS supervisor keyboard display console pci disk files pipes shell)
larix_boot_test(display ALONE)

# The mouse moves a pointer on the screen while the shell works.
larix_image(pointer PROGRAMS
    supervisor keyboard display console pci disk files pipes pointer shell)
larix_boot_test(pointer ALONE)

# A program whose memory grows: lists, texts and many small pieces.
larix_image(grower PROGRAMS supervisor grower)
larix_boot_test(grower)

# The window service: two programs have a window each. Keys reach the active one,
# and the mouse makes a window the active one and moves it.
larix_image(windows PROGRAMS
    supervisor keyboard display windows painter-a painter-b fixed-font)
larix_boot_test(windows ALONE)

# The windows come back after the window service and the driver for the screen
# were ended several times at different moments, and their programs keep running.
larix_image(windows-again PROGRAMS
    supervisor keyboard display windows painter-a painter-b shaker fixed-font)
larix_boot_test(windows-again ALONE)

# A terminal in a window runs a shell from the disk. The shell connects programs
# with a pipe and sends their output into a file, as it does at the console.
larix_image(terminal PROGRAMS
    supervisor keyboard display windows console pci disk files pipes terminal fixed-font)
larix_boot_test(terminal ALONE)

# Two terminals run a shell each. Ctrl+C stops only the program in the terminal
# whose window is the active one.
larix_boot_test(terminals IMAGE terminal ALONE)

# A window with a field for text, a button and a list. Text is copied from its
# field into a terminal, and from the terminal back into the field.
larix_image(copy PROGRAMS
    supervisor keyboard display windows console pci disk files pipes terminal form fixed-font)
larix_boot_test(copy ALONE)

# The desktop: a bar at the lower edge of the screen that starts a terminal, shows
# its window and shows the time.
# The image is the one that people start, with all text in the fixed font, which
# the tests can read.
larix_image(desktop PROGRAMS
    supervisor keyboard display windows console clock pci disk files pipes hardware hello
    desktop fixed-font)
larix_boot_test(desktop TIME 2030-01-02T03:04:05 ALONE)

# The image that people start shows the text of the bar, of buttons and of title
# bars in the font with outlines.
larix_boot_test(fonts IMAGE larixos ALONE)

# With the mouse alone: open a text file from the window with the files, open a
# terminal, copy text from it into the file, and save the file.
larix_boot_test(session IMAGE desktop ALONE)

# A click on the last button of the bar switches the machine off.
larix_boot_test(off IMAGE desktop ALONE)

# The driver for the clock chip tells the date and the time that the virtual
# machine was started with.
larix_image(clock PROGRAMS supervisor clock today)
larix_boot_test(clock TIME 2030-01-02T03:04:05)

# A service and a program that talk through code generated from a description.
larix_image(interface PROGRAMS starter calculator asker)
larix_boot_test(interface)

# Programs that give their children other priorities than their own, and check
# which of them run when. Each one needs the machine for itself, because it has the
# highest priority and measures times.
larix_image(priority PROGRAMS starter urgency)
larix_boot_test(priority ALONE)
larix_image(lending PROGRAMS starter lending)
larix_boot_test(lending ALONE)

# How long messages take, and for how long the kernel blocks interrupts. Each one
# is measured without other programs.
larix_image(speed PROGRAMS starter speed echo)
larix_boot_test(speed ALONE)
larix_image(blocked PROGRAMS starter blocked echo)
larix_boot_test(blocked ALONE)

# --- The same system with several CPU cores -------------------------------------------

# The tests of the kernel itself above check the order in which threads run, which
# is another one as soon as two of them run at the same time. So only the tests of
# the whole system run again here: all of them with two cores, and the larger ones
# with four and with eight.
#
# A virtual machine with many more cores than this computer has is very slow: the
# kernel lock serves the cores in their order, and each one waits until the
# computer runs the virtual core whose turn it is. So a test runs only with up to
# twice as many cores as the computer has.
include(ProcessorCount)
ProcessorCount(real_cores)
math(EXPR most_cores "2 * ${real_cores}")

foreach(test supervisor restart waiting-service disk files broken-files pipes console start
        shell interrupt shutdown programs interface)
    set(image ${test})
    if(test STREQUAL "shutdown")
        set(image interrupt)
    endif()
    larix_boot_test(${test}-2-cores IMAGE ${image} EXPECTED ${test} CORES 2 ALONE)
endforeach()
larix_boot_test(boot-2-cores IMAGE boot EXPECTED boot CORES 2 ALONE)
larix_kept_test(kept-2-cores kept 2 kept-before kept-after)
larix_kept_test(broken-drivers-2-cores broken-drivers 2 broken-drivers)

foreach(count 4 8)
    if(count LESS_EQUAL most_cores)
        larix_boot_test(boot-${count}-cores IMAGE boot EXPECTED boot CORES ${count} ALONE)
        foreach(test start shell interrupt programs)
            larix_boot_test(${test}-${count}-cores IMAGE ${test} EXPECTED ${test}
                CORES ${count} ALONE)
        endforeach()
        larix_kept_test(broken-drivers-${count}-cores broken-drivers ${count} broken-drivers)
    endif()
endforeach()
