# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# The functions that describe kernels, test programs, disk images and tests.

# larix_kernel(NAME MAIN_FILE [OUTPUT_DIRECTORY DIR] [DEFINES ...])
#
# A kernel with this main file. The target is kernel_NAME, the file NAME.elf.
function(larix_kernel name main)
    cmake_parse_arguments(PARSE_ARGV 2 arg "" "OUTPUT_DIRECTORY" "DEFINES")
    if(NOT arg_OUTPUT_DIRECTORY)
        set(arg_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/test-kernels)
    endif()
    add_executable(kernel_${name} ${main} $<TARGET_OBJECTS:kernel_common>)
    target_compile_options(kernel_${name} PRIVATE ${LARIX_KERNEL_FLAGS})
    target_compile_definitions(kernel_${name} PRIVATE ${arg_DEFINES})
    target_include_directories(kernel_${name} PRIVATE ${CMAKE_SOURCE_DIR}/kernel/include)
    target_link_options(kernel_${name} PRIVATE ${LARIX_KERNEL_LINK_FLAGS})
    set_target_properties(kernel_${name} PROPERTIES
        OUTPUT_NAME ${name}
        SUFFIX .elf
        RUNTIME_OUTPUT_DIRECTORY ${arg_OUTPUT_DIRECTORY}
        LINK_DEPENDS ${LARIX_KERNEL_SCRIPT})
endfunction()

# larix_c_program(NAME SOURCES ... [DEFINES ...] [LINK_OPTIONS ...])
#
# A program in C for LarixOS, which only tests use. The target is program_NAME, the
# file is NAME in the folder of the programs.
function(larix_c_program name)
    cmake_parse_arguments(PARSE_ARGV 1 arg "" "" "SOURCES;DEFINES;LINK_OPTIONS")
    add_executable(program_${name} ${arg_SOURCES})
    target_compile_options(program_${name} PRIVATE
        ${LARIX_TARGET} -std=c17 -ffreestanding -O2 -g ${LARIX_WARNINGS} ${LARIX_PATHS}
        -fno-pic -fno-stack-protector -fno-asynchronous-unwind-tables)
    target_compile_definitions(program_${name} PRIVATE ${arg_DEFINES})
    target_include_directories(program_${name} PRIVATE ${CMAKE_SOURCE_DIR}/kernel/include)
    target_link_options(program_${name} PRIVATE
        ${LARIX_TARGET} -fuse-ld=lld -nostdlib -static
        -Wl,-z,max-page-size=4096 -Wl,-z,noexecstack -Wl,--strip-debug
        ${arg_LINK_OPTIONS})
    set_target_properties(program_${name} PROPERTIES
        OUTPUT_NAME ${name}
        RUNTIME_OUTPUT_DIRECTORY ${LARIX_PROGRAMS_DIR})
endfunction()

# larix_program_with_c_library(NAME SOURCES ...)
#
# A program in C for LarixOS that uses the C library and its header files, and
# nothing of the kernel. The target is program_NAME, the file is NAME in the folder
# of the programs.
function(larix_program_with_c_library name)
    cmake_parse_arguments(PARSE_ARGV 1 arg "" "" "SOURCES")
    add_executable(program_${name} ${arg_SOURCES})
    target_compile_options(program_${name} PRIVATE
        ${LARIX_TARGET} -std=c17 -ffreestanding -O2 -g ${LARIX_WARNINGS} ${LARIX_PATHS}
        -fno-pic -fno-stack-protector -fno-asynchronous-unwind-tables)
    target_include_directories(program_${name} PRIVATE ${CMAKE_SOURCE_DIR}/lib/c/include)
    target_link_options(program_${name} PRIVATE
        ${LARIX_TARGET} -fuse-ld=lld -nostdlib -static
        -Wl,-z,max-page-size=4096 -Wl,-z,noexecstack -Wl,--strip-debug
        # The library contains much that a single program does not use.
        -Wl,--gc-sections)
    target_link_libraries(program_${name} PRIVATE ${LARIX_C_LIBRARY})
    add_dependencies(program_${name} c_library)
    set_target_properties(program_${name} PROPERTIES
        OUTPUT_NAME ${name}
        RUNTIME_OUTPUT_DIRECTORY ${LARIX_PROGRAMS_DIR}
        LINK_DEPENDS ${LARIX_C_LIBRARY})
endfunction()

# larix_image(NAME [KERNEL KERNEL_NAME] [PROGRAMS ...])
#
# A disk image NAME.img that boots a kernel and gives it these programs, in this
# order. Without KERNEL, it is the normal kernel.
function(larix_image name)
    cmake_parse_arguments(PARSE_ARGV 1 arg "" "KERNEL" "PROGRAMS")
    if(NOT arg_KERNEL)
        set(arg_KERNEL larix)
    endif()
    list(TRANSFORM arg_PROGRAMS PREPEND ${LARIX_PROGRAMS_DIR}/)
    set(image ${CMAKE_BINARY_DIR}/${name}.img)
    set(rust "")
    if(arg_PROGRAMS)
        set(rust rust_programs)
    endif()
    add_custom_command(
        OUTPUT ${image}
        COMMAND ${CMAKE_SOURCE_DIR}/tools/make-image.py ${image} $<TARGET_FILE:kernel_${arg_KERNEL}>
                ${LARIX_LIMINE_EFI} ${LARIX_LIMINE_CONF} ${arg_PROGRAMS}
        DEPENDS kernel_${arg_KERNEL} ${LARIX_LIMINE_EFI} ${LARIX_LIMINE_CONF} ${arg_PROGRAMS}
                ${CMAKE_SOURCE_DIR}/tools/make-image.py ${rust}
        VERBATIM)
    # Other folders can depend on a target, but not on a file that is made here.
    string(REPLACE "/" "_" target image_${name})
    add_custom_target(${target} DEPENDS ${image})
    set_property(GLOBAL APPEND PROPERTY LARIX_IMAGES ${target})
endfunction()

# larix_boot_test(NAME [IMAGE IMAGE_NAME] [KERNEL KERNEL_NAME] [EXPECTED FILE]
#                 [CORES COUNT] [TIME DATE_AND_TIME] [ALONE])
#
# A test that boots an image and checks the messages that tests/expected/NAME
# lists. Without IMAGE, the image has the name of the test, and EXPECTED names
# another file with messages. KERNEL names the kernel in the image, for the names
# in a crash report. CORES gives the virtual machine that many CPU cores in place
# of one. TIME sets the clock chip of the virtual machine, as in 2030-01-02T03:04:05.
# ALONE marks a test that needs the machine for itself: one that measures
# times, or one in which the supervisor ends a service that does not answer within
# a second.
function(larix_boot_test name)
    cmake_parse_arguments(PARSE_ARGV 1 arg "ALONE" "IMAGE;KERNEL;EXPECTED;CORES;TIME" "")
    if(NOT arg_IMAGE)
        set(arg_IMAGE ${name})
    endif()
    if(NOT arg_KERNEL)
        set(arg_KERNEL larix)
    endif()
    if(NOT arg_EXPECTED)
        set(arg_EXPECTED ${name})
    endif()
    set(cores "")
    if(arg_CORES)
        set(cores -smp ${arg_CORES})
    endif()
    set(time "")
    if(arg_TIME)
        set(time -rtc base=${arg_TIME})
    endif()
    add_test(NAME ${name}
        COMMAND ${CMAKE_SOURCE_DIR}/tests/boot.py
                ${CMAKE_SOURCE_DIR}/tests/expected/${arg_EXPECTED}
                $<TARGET_FILE:kernel_${arg_KERNEL}> ${LARIX_QEMU} ${cores} ${time}
                -drive format=raw,file=${CMAKE_BINARY_DIR}/${arg_IMAGE}.img)
    set_tests_properties(${name} PROPERTIES
        ENVIRONMENT MEASUREMENTS=${CMAKE_BINARY_DIR}/measurements.log)
    if(arg_ALONE)
        set_tests_properties(${name} PROPERTIES RUN_SERIAL TRUE)
    endif()
endfunction()

# larix_kept_test(NAME IMAGE CORES EXPECTED...)
#
# A test whose disk keeps what is written. The machine boots once for each expected
# file, and a tool that we have not written checks the disk afterwards. The machine
# has CORES CPU cores.
function(larix_kept_test name image cores)
    list(TRANSFORM ARGN PREPEND ${CMAKE_SOURCE_DIR}/tests/expected/ OUTPUT_VARIABLE expected)
    list(JOIN expected "," expected)
    add_test(NAME ${name}
        COMMAND ${CMAKE_SOURCE_DIR}/tests/kept.py ${name} ${expected}
                $<TARGET_FILE:kernel_larix> ${LARIX_DATA_DISK} ${LARIX_UEFI_VARS} ${LARIX_QEMU}
                -smp ${cores}
                -drive format=raw,snapshot=on,file=${CMAKE_BINARY_DIR}/${image}.img)
    # The supervisor in it ends a service that does not answer within a second.
    set_tests_properties(${name} PROPERTIES RUN_SERIAL TRUE)
endfunction()

# larix_run(TARGET IMAGE_NAME [CORES COUNT])
#
# A target that starts an image in QEMU, with the serial port in the terminal. Only
# the real system can use more than one CPU core: the kernels for tests leave the
# other cores to the boot loader.
function(larix_run target image)
    cmake_parse_arguments(PARSE_ARGV 2 arg "" "CORES" "")
    string(REPLACE "/" "_" image_target image_${image})
    set(cores "")
    if(arg_CORES)
        set(cores -smp ${arg_CORES})
    endif()
    add_custom_target(${target}
        COMMAND ${LARIX_QEMU} ${cores}
                -drive format=raw,file=${CMAKE_BINARY_DIR}/${image}.img -serial stdio
        DEPENDS ${image_target} machine_files
        USES_TERMINAL VERBATIM)
endfunction()
