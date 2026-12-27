// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The interface of the kernel for programs.
//
// A program puts the number of the call into rax and up to four arguments into
// rdi, rsi, rdx and r10, and runs the instruction "syscall". The result is in rax.
// A negative one is an error. rcx and r11 change, all other registers do not.
//
// Programs refer to processes, memory and channels by numbers, called handles. Each process
// has its own table of handles. An entry says what the number stands for and what
// the process may do with it. A program can use only what is in its table.

#ifndef LARIX_SYSCALL_H
#define LARIX_SYSCALL_H

#include <stdint.h>

// All times are in nanoseconds, however exact the timer of the machine is.
#define MILLISECOND 1000000ULL
#define SECOND 1000000000ULL
#define TIME_FOREVER UINT64_MAX

// Stands for the calling process itself. It is always there.
enum { HANDLE_SELF = 0 };

// What a handle allows.
enum {
    RIGHT_READ = 1 << 0,    // Map memory for reading, or read ports.
    RIGHT_WRITE = 1 << 1,   // Map memory for writing, or write to ports.
    RIGHT_EXECUTE = 1 << 2, // Map memory to run code in it.
    RIGHT_CONTROL = 1 << 3, // Prepare, start and end a process, and wait for its end.
                            // Or receive the interrupts of a line.
    RIGHT_GIVE = 1 << 4,    // Give the handle to other processes.
    RIGHT_CALL = 1 << 5,    // Send messages into a channel and get replies.
    RIGHT_NOTIFY = 1 << 6,  // Send notifications into a channel.
    RIGHT_RECEIVE = 1 << 7, // Receive from a channel. This makes a program a service.
    RIGHT_ADDRESS = 1 << 8, // Learn where memory is, to tell a device.
};

// How memory can be mapped. Writing and running code at once is not possible.
enum memory_rights {
    MEMORY_READ,
    MEMORY_WRITE, // Includes reading.
    MEMORY_EXECUTE, // Includes reading.
};

enum {
    // Ends the process. Argument: a result from 0 to 255 for whoever waits for it.
    SYSCALL_EXIT,

    // Prints text, for finding errors. Arguments: address, length. Temporary, until
    // programs can send messages to a service for the screen.
    SYSCALL_PRINT,

    // Waits for at least this time. Argument: nanoseconds.
    SYSCALL_SLEEP,

    // Removes a handle from the table. The object itself disappears when nothing
    // uses it any more. Argument: handle.
    SYSCALL_CLOSE,

    // Creates memory that contains only zeros. Argument: size in bytes, which is
    // rounded up to whole pages. Returns a handle with all rights.
    SYSCALL_MEMORY_CREATE,

    // Makes memory accessible in a process. Arguments: process, memory, address,
    // enum memory_rights. The address must be the start of a page.
    SYSCALL_MEMORY_MAP,

    // Undoes this. Arguments: process, address.
    SYSCALL_MEMORY_UNMAP,

    // Creates an empty process. Arguments: address and length of its name. Returns a
    // handle with all rights.
    SYSCALL_PROCESS_CREATE,

    // Copies a handle into the table of another process. Arguments: process, handle,
    // rights, which can only be fewer than the handle has, and label. Returns the
    // number in the other table. As long as a process has not started, it cannot get
    // handles of processes that have not started either.
    //
    // A service gets the label of a handle with each call that uses it. So it can
    // tell who calls or what the handle stands for. Only a service itself can choose
    // labels for its channel. All others have to pass 0, which keeps the label.
    SYSCALL_PROCESS_GIVE,

    // Starts a process. Arguments: process, address of the first instruction, stack,
    // and any value, which the program finds in rdi.
    SYSCALL_PROCESS_START,

    // Waits until a process has ended. Argument: process. Returns its result,
    // PROCESS_CRASHED or PROCESS_ENDED.
    SYSCALL_PROCESS_WAIT,

    // Ends a process, whatever it is doing. It does not run any further. What it has
    // used becomes free a moment later, and SYSCALL_PROCESS_WAIT returns when that is
    // done. Argument: process. Not an error if the process has ended already.
    SYSCALL_PROCESS_END,

    // Asks for a notification when a process ends. Arguments: process, channel, bits,
    // of which at least one must be set. The channel needs the right to notify. If the
    // process has ended already, the notification is sent at once. A process has one
    // such request at most, and a new one replaces it.
    SYSCALL_PROCESS_WATCH,

    // Creates a channel. Returns a handle with all rights.
    SYSCALL_CHANNEL_CREATE,

    // Sends a message and waits for the reply, which replaces the message. Arguments:
    // channel, address of a struct message, time limit in nanoseconds.
    SYSCALL_CALL,

    // Waits for the next message or notification. Arguments: channel, address of a
    // struct message, time limit in nanoseconds. Returns RECEIVED_CALL or
    // RECEIVED_NOTIFICATION.
    SYSCALL_RECEIVE,

    // Answers a call. Arguments: channel, "caller" from the received message, address
    // of a struct message.
    SYSCALL_REPLY,

    // Answers a call and waits for the next one, without a time limit. Faster than both
    // on their own. Arguments: channel, "caller", address of the reply, address for the
    // next message, which can be the same. If answering fails, it does not wait.
    SYSCALL_REPLY_AND_RECEIVE,

    // Sends a notification, which never waits. Arguments: channel, bits. If nobody has
    // received the previous one yet, the bits of both are combined.
    SYSCALL_NOTIFY,

    // Creates a handle for some of the ports that another handle covers. Arguments:
    // ports, first port, number of ports. Returns a handle with the same rights.
    SYSCALL_PORTS_PART,

    // Reads a value from a port of a device. Arguments: ports, port, size of the
    // value, which is 1, 2 or 4 bytes. Returns the value.
    SYSCALL_PORT_READ,

    // Writes a value to a port. Arguments: ports, port, size, value.
    SYSCALL_PORT_WRITE,

    // Creates a handle for one of the interrupt lines that another handle covers.
    // Arguments: interrupts, line. Returns a handle with the same rights.
    SYSCALL_INTERRUPT_PART,

    // Asks for a notification for each interrupt of a line. Arguments: interrupts,
    // which must stand for a single line, channel, bits. The channel needs the right
    // to notify. Only one handle per line can ask at a time.
    //
    // After each interrupt, the kernel blocks the line. The program has to allow it
    // again with the next call. It should do so before it asks the device what has
    // happened: on some lines, what happens while the line is blocked gets lost.
    SYSCALL_INTERRUPT_BIND,

    // Allows the interrupts of a line again. Argument: interrupts.
    SYSCALL_INTERRUPT_ALLOW,

    // Returns what a device has to send to interrupt on a line: a value in the lowest
    // 16 bits of the result, and the address to send it to in the bits above.
    // Argument: interrupts, which must stand for a single line from WIRED_LINES on.
    // The lines before are wires.
    SYSCALL_INTERRUPT_MESSAGE,

    // Creates memory for the registers of a device. Arguments: device memory,
    // physical address, size in bytes. Returns a handle for reading, writing and
    // giving. The kernel never reads or writes such memory for a program, so it
    // cannot contain messages or names.
    SYSCALL_DEVICE_MEMORY,

    // Creates memory that a device can use by itself. Arguments: device memory, size
    // in bytes. Returns a handle as SYSCALL_MEMORY_CREATE does, but without the right
    // to run code, and with the right to learn where the memory is.
    SYSCALL_DEVICE_BUFFER,

    // Returns the physical address of memory, which is in one piece. Argument:
    // memory, with the right for it.
    SYSCALL_MEMORY_ADDRESS,

    // Returns the time since the start of the system in nanoseconds.
    SYSCALL_TIME,

    // Returns the longest time in nanoseconds for which the kernel has blocked all
    // interrupts since the last question. For tests.
    SYSCALL_LONGEST_BLOCK,

    // Sets how urgent a process is, before it starts. Arguments: process, priority.
    // The priority cannot be higher than the one of the caller. Without this call,
    // a process gets the priority of the process that has created it.
    SYSCALL_PROCESS_PRIORITY,

    // Switches the machine off. Argument: a handle for all ports, for reading and
    // writing. Who has that can do everything with the machine anyway. Returns only
    // if the handle does not allow it.
    SYSCALL_POWER_OFF,

    // Tells about the next running process. Arguments: a handle for all ports, as
    // for SYSCALL_POWER_OFF, a number, and the address of a struct process_info.
    // The kernel fills it for the process with the lowest number that is higher
    // than the given one. Returns 1, or 0 if there is no such process. A list of
    // all processes starts with the number 0.
    SYSCALL_PROCESS_INFO,

    // Ends the process with a number, as SYSCALL_PROCESS_END does. Arguments: a
    // handle for all ports, and the number.
    SYSCALL_PROCESS_END_NUMBER,

    // Gives the screen to the caller, for a driver outside of the kernel. Arguments:
    // a handle for all memory of devices, and the address of a struct screen_info,
    // which the kernel fills. Returns a handle for the memory of the screen. From
    // then on, the kernel draws on the screen only for the report about its own
    // crash. Can be called again, for the same memory.
    SYSCALL_SCREEN_TAKE,
};

// The priorities of processes. A process with a higher one always runs first, and
// processes with the same one take turns. The first process has the highest.
enum { PRIORITY_LOWEST = 1, PRIORITY_HIGHEST = 31 };

enum { RECEIVED_CALL = 0, RECEIVED_NOTIFICATION = 1 };

enum { LARGEST_MESSAGE = 1024, MOST_PASSED_HANDLES = 4 };

// Larger data goes through memory whose handle is passed on.
struct message {
    // Set by the kernel for the receiver.
    uint64_t label;  // Of the handle that the caller has used.
    uint64_t caller; // For SYSCALL_REPLY.
    uint64_t bits;   // Of a notification.

    // Set by the sender.
    uint64_t size; // Bytes of data in use. Only these are copied.
    uint64_t handle_count;
    // Handles to pass on, as with SYSCALL_PROCESS_GIVE. The receiver finds the numbers
    // in its own table here and has to close them at some time.
    struct {
        uint64_t number;
        uint64_t rights;
        uint64_t label;
    } handles[MOST_PASSED_HANDLES];
    uint8_t data[LARGEST_MESSAGE];
};
// Programs in other languages rely on it.
_Static_assert(sizeof(struct message) == 1160, "the layout of messages has changed");

// What SYSCALL_SCREEN_TAKE tells about the screen. Its memory has 32 bits for each
// pixel, line by line.
struct screen_info {
    uint64_t width;  // Visible pixels in a line.
    uint64_t height; // Lines.
    uint64_t stride; // Pixels from the start of one line to the start of the next.
    uint64_t red_shift; // Where the 8 bits of each colour are in a pixel.
    uint64_t green_shift;
    uint64_t blue_shift;
};
_Static_assert(sizeof(struct screen_info) == 48, "the layout has changed");

// What SYSCALL_PROCESS_INFO tells about a process.
struct process_info {
    uint64_t number;   // Every process gets its own, in the order of their creation.
    uint64_t priority;
    uint64_t memory;   // Bytes that are mapped into it.
    uint64_t time;     // Nanoseconds for which it has used the CPU.
    char name[32];     // With a zero byte behind it.
};
_Static_assert(sizeof(struct process_info) == 64, "the layout has changed");

// Results of SYSCALL_PROCESS_WAIT that no program can choose by itself.
enum {
    PROCESS_CRASHED = 256, // It did something forbidden.
    PROCESS_ENDED = 257,   // Something has used SYSCALL_PROCESS_END.
};

enum {
    LONGEST_PRINT = 256,
    LONGEST_NAME = 31,
    LARGEST_MEMORY = 16 * 1024 * 1024,
    MOST_HANDLES = 64, // Including HANDLE_SELF.
};

enum {
    ERROR_UNKNOWN_CALL = -1,
    ERROR_BAD_ADDRESS = -2,  // The process has no access there, or it is in use.
    ERROR_BAD_ARGUMENT = -3, // Too large, or impossible for another reason.
    ERROR_BAD_HANDLE = -4,   // Not in the table, or for another kind of object.
    ERROR_NO_RIGHT = -5,     // The handle does not allow this.
    ERROR_NO_MEMORY = -6,
    ERROR_TABLE_FULL = -7,
    ERROR_WRONG_STATE = -8, // The process has already started, or not yet.
    ERROR_TIME_OVER = -9,
    ERROR_SERVICE_GONE = -10, // Nobody can receive or answer any more.
    ERROR_CALLER_GONE = -11,  // Nobody waits for this reply.
};

// The kernel starts only the first program. Its first handle is for memory that
// contains this list, with all other files that the boot loader has loaded. The next
// three are for all ports, all interrupt lines and all memory of devices.
enum {
    HANDLE_FILE_LIST = 1,
    HANDLE_ALL_PORTS = 2,
    HANDLE_ALL_INTERRUPTS = 3,
    HANDLE_DEVICE_MEMORY = 4,
};
enum { WIRED_LINES = 16 };
enum { MOST_FILES = 16 };
struct file_list {
    uint64_t count;
    struct {
        char name[LONGEST_NAME + 1];
        uint64_t size;
        uint64_t memory; // A handle that allows reading and giving.
    } files[MOST_FILES];
};
// Programs in other languages rely on it.
_Static_assert(sizeof(struct file_list) == 776, "the layout of the file list has changed");

#endif
