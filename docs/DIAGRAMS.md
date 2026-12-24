# Diagrams

These diagrams show how the parts of Larix fit together. They describe the code as it is now. Parts that are only planned are drawn with dashed borders. The text for each topic is in [ARCHITECTURE.md](ARCHITECTURE.md).

## Overview

Programs run in the unprivileged mode of the CPU. They reach the kernel only through system calls, and every call that names an object goes through the handle table of the calling process.

```mermaid
flowchart TB
    subgraph user["Unprivileged mode"]
        starter["starter<br/>the first program"]
        programs["other programs<br/>started by starter"]
        services["services and drivers"]:::planned
    end

    subgraph kernel["Larix kernel"]
        entry["entry<br/>system calls, interrupts, exceptions"]
        syscalls["system calls<br/>check handles and rights"]
        messages["messages"]:::planned
        subgraph model["Objects"]
            process["processes"]
            memory["memory"]
        end
        threads["threads and scheduling"]
        base["pages and heap"]
        arch["CPU-specific code<br/>address spaces, stacks, timer"]
    end

    hardware["Hardware"]

    starter -- "syscall" --> entry
    programs -- "syscall" --> entry
    services -.-> entry
    entry --> syscalls
    syscalls --> process
    syscalls --> memory
    syscalls -.-> messages
    process --> threads
    process --> arch
    memory --> base
    threads --> arch
    base --> arch
    arch --> hardware
    hardware -- "interrupts" --> entry

    classDef planned stroke-dasharray: 5 5
```

## Kernel modules

An arrow means "calls". Output (`kprintf`, `screen`, `panic`) is left out, because almost everything uses it.

The upper part of the kernel deals with programs and what they may use:

```mermaid
flowchart TB
    limine["boot/limine.c<br/>fills in boot_info"]
    main["main.c<br/>kernel_main()"]
    program["program.c<br/>starts the first program"]
    elf["elf.c<br/>reads ELF files"]
    entry["arch/x86_64/interrupt.c<br/>entry into the kernel"]
    syscall["syscall.c<br/>syscall_run()"]
    process["process.c"]
    object["object.c<br/>references and handle tables"]
    memory["memory.c"]
    thread["thread.c"]

    limine --> main
    main --> program
    program --> elf
    program --> process
    elf --> process
    entry --> syscall
    entry -- "a program crashed" --> process
    syscall --> process
    syscall --> object
    syscall --> memory
    syscall --> thread
    process <--> object
    process --> memory
    object --> memory
    process <--> thread
```

The lower part shares the CPU and the memory of the machine:

```mermaid
flowchart TB
    process["process.c"]
    memory["memory.c"]
    thread["thread.c"]
    lock["lock.c<br/>the kernel lock"]
    heap["heap.c<br/>small objects of the kernel"]
    pages["pages.c<br/>physical memory"]

    subgraph arch["arch/x86_64"]
        interrupt["interrupt.c, interrupt_stubs.S<br/>entry into the kernel"]
        devices["timer.c, keyboard.c, apic.c"]
        user["user.c<br/>leaving to a program"]
        paging["paging.c<br/>address spaces"]
        stack["stack.c, stack_switch.S"]
    end

    interrupt --> lock
    interrupt --> devices
    interrupt --> thread
    devices --> thread
    thread <--> lock
    process --> user
    process --> paging
    thread --> user
    thread --> paging
    thread --> stack
    process --> heap
    thread --> heap
    memory --> heap
    memory --> pages
    heap --> pages
    paging --> pages
    stack --> pages
```

Three pairs depend on each other:

- `object.c` and `process.c`: releasing the last reference destroys the process, and a process releases the objects in its table.
- `thread.c` and `process.c`: a process starts its thread, and the thread tells the process when it has ended.
- `lock.c` and `thread.c`: releasing the lock lets a more important thread run.

## Objects, handles and references

Everything that a program can have a handle for is an object. An object exists as long as something refers to it.

```mermaid
classDiagram
    direction LR

    class object {
        type
        references
    }
    class process {
        state
        name
        space
        result
        waiting_for_end
    }
    class memory {
        physical
        pages
        allocated
    }
    class handle_table {
        handles[64]
    }
    class handle {
        rights
    }
    class mapping {
        address
    }
    class thread {
        priority
        stack
        float_state
    }

    object <|-- process
    object <|-- memory
    process "1" *-- "1" handle_table
    handle_table "1" *-- "0..63" handle
    handle --> object : reference
    process "1" *-- "0..*" mapping
    mapping --> memory : reference
    thread --> process : reference
```

Who holds a reference:

| Holder | Object | From | Until |
|---|---|---|---|
| Entry in a handle table | process or memory | create or give | close, or the end of the process that owns the table |
| Mapping | memory | map | unmap, or the end of the process |
| Thread | its process | start | the thread has ended and its stack is free |
| `process_wait()` | the process it waits for | start of the wait | the result is read |
| `kernel_main()` | the first process | `program_start_first()` | right after it has started |

Number 0 is `HANDLE_SELF`. It stands for the calling process, has no entry in the table and holds no reference.

## Shared memory

A memory object is a piece of physical memory. It can be mapped in several processes, at different addresses and with different rights. This is how starter fills the memory of a program it loads.

```mermaid
flowchart LR
    subgraph starter["starter"]
        s_handle["handle<br/>closed after mapping"]
        s_map["mapping at 0x20000000<br/>write"]
    end
    subgraph child["new process"]
        c_map["mapping at the address<br/>from the ELF file, execute"]
    end
    object["memory object<br/>references: 2"]
    physical["physical pages"]

    s_handle -. "close" .-> object
    s_map -- "reference" --> object
    c_map -- "reference" --> object
    object --> physical
```

## Rights

Every call that uses a handle goes through `find()` in `syscall.c`. This is the only place where the kernel decides what a program may do.

```mermaid
flowchart TB
    start(["a call names a handle"])
    self{"number is<br/>HANDLE_SELF?"}
    exists{"entry in the table<br/>of the caller?"}
    type{"object has the<br/>expected type?"}
    rights{"entry has all<br/>needed rights?"}
    current["the calling process"]
    ok["the object is used"]
    bad["ERROR_BAD_HANDLE"]
    no["ERROR_NO_RIGHT"]

    start --> self
    self -- "yes, and a process is expected" --> current
    self -- "otherwise" --> exists
    exists -- "no" --> bad
    exists -- "yes" --> type
    type -- "no" --> bad
    type -- "yes" --> rights
    rights -- "no" --> no
    rights -- "yes" --> ok
```

What each call needs:

| Call | Handle | Needed right | Returns |
|---|---|---|---|
| `EXIT`, `PRINT`, `SLEEP` | none | | |
| `CLOSE` | any | none | |
| `MEMORY_CREATE` | none | | memory with read, write, execute, give |
| `MEMORY_MAP` | process | control | |
| | memory | read, and write or execute if mapped that way | |
| `MEMORY_UNMAP` | process | control | |
| `PROCESS_CREATE` | none | | process with control, give |
| `PROCESS_GIVE` | process that receives | control | number in the other table |
| | handle that is given | give, and at least the rights that are passed on | |
| `PROCESS_START` | process | control | |
| `PROCESS_WAIT` | process | control | result of the process |

Rights only become fewer on the way:

```mermaid
flowchart LR
    create["MEMORY_CREATE<br/>read, write, execute, give"]
    give1["PROCESS_GIVE<br/>read, give"]
    give2["PROCESS_GIVE<br/>read"]
    stop["cannot be given again<br/>ERROR_NO_RIGHT"]

    create -- "to process A" --> give1
    give1 -- "to process B" --> give2
    give2 --> stop
```

## A system call

```mermaid
sequenceDiagram
    participant P as Program
    participant E as syscall_entry<br/>interrupt_stubs.S
    participant I as interrupt_handle()<br/>interrupt.c
    participant S as syscall_run()<br/>syscall.c
    participant K as process, memory,<br/>object, thread

    P->>E: syscall, number in rax,<br/>arguments in rdi, rsi, rdx, r10
    Note over E: The CPU blocks interrupts.<br/>Switch to the kernel stack of the thread.<br/>Push what an interrupt would push.<br/>Save all registers.
    E->>I: registers
    I->>I: kernel_lock_in_interrupt()
    I->>S: number and arguments
    S->>S: find(): handle to object,<br/>check type and rights
    S->>K: for example process_map()
    Note over K: Addresses from the program are looked up<br/>in its page tables, never used directly.
    K-->>S: 0 or an error
    S-->>I: result
    I->>I: store the result in rax<br/>kernel_unlock_in_interrupt()
    Note over I: A more important thread that<br/>became ready runs first.
    I-->>E: return
    E-->>P: restore registers, iretq
```

## Interrupts and exceptions

System calls, interrupts and exceptions all arrive in `interrupt_handle()`.

```mermaid
flowchart TB
    stub["interrupt_stubs.S<br/>saves the registers"]
    handle{"interrupt_handle()<br/>which number?"}

    syscall["syscall_run()"]
    report["exception_report()<br/>prints a crash report"]
    who{"caused by<br/>a program?"}
    crash["process_exit(PROCESS_CRASHED)<br/>only this program ends"]
    halt["arch_halt()<br/>the system stops"]
    timer["timer_interrupt()<br/>counts the time"]
    turn["thread_timer()<br/>wakes sleepers, next thread runs"]
    keyboard["keyboard_interrupt()<br/>stores the key, wakes readers"]
    spurious["return at once"]
    back["restore the registers, iretq"]

    stub --> handle
    handle -- "48: system call" --> syscall
    handle -- "0 to 31: exception" --> report
    handle -- "32: timer" --> timer
    handle -- "33: keyboard" --> keyboard
    handle -- "47: spurious" --> spurious
    report --> who
    who -- "yes" --> crash
    who -- "no" --> halt
    timer --> turn
    syscall --> back
    turn --> back
    keyboard --> back
    spurious --> back
```

## Life of a process

```mermaid
stateDiagram-v2
    [*] --> NEW: PROCESS_CREATE
    NEW --> RUNNING: PROCESS_START
    RUNNING --> ENDED: EXIT or exception
    NEW --> [*]: last reference released
    ENDED --> [*]: last reference released

    note right of NEW
        Has an empty address space and an empty table.
        Others map memory into it and give it handles.
        It cannot get a handle of another new process.
    end note
    note right of RUNNING
        Has one thread and one more reference, held by the thread.
        Map, unmap and give still work.
        Others can wait for it.
    end note
    note right of ENDED
        Mappings, handles and address space are gone.
        Only the result remains, for whoever waits.
        Map, give and start return ERROR_WRONG_STATE.
    end note
```

## Starting a program

The kernel has no call that starts a program from a file. A program builds another one from single steps. This is what starter does for each file. `elf_load()` is the same code that the kernel uses for starter itself.

```mermaid
sequenceDiagram
    participant S as starter
    participant K as Kernel
    participant C as New process

    S->>K: PROCESS_CREATE(name)
    K-->>S: handle with control, give
    S->>K: MEMORY_MAP(self, file, 0x10000000, read)
    Note over S: elf_load() reads the file

    loop each part of the program
        S->>K: MEMORY_CREATE(size)
        K-->>S: handle
        S->>K: MEMORY_MAP(new process, memory, address, rights of the part)
        S->>K: MEMORY_MAP(self, memory, window, write)
        S->>K: CLOSE(memory)
        Note over S: copies the part into the window
        S->>K: MEMORY_UNMAP(self, window)
    end

    Note over S,K: The same once more for the stack, without copying.
    S->>K: PROCESS_START(new process, start, stack, argument)
    K->>C: new thread, arch_user_enter()
    S->>K: MEMORY_UNMAP(self, file)
    S->>K: PROCESS_WAIT(new process)
    C->>K: EXIT(result)
    K-->>S: result, or PROCESS_CRASHED
    S->>K: CLOSE(new process)
```

## End of a process

A thread cannot free the stack it is running on, so the next thread cleans up after it.

```mermaid
sequenceDiagram
    participant P as Program
    participant K as Kernel, in the thread<br/>of the program
    participant N as Next thread
    participant W as Waiting thread

    W->>W: process_wait(): keeps a reference,<br/>thread_wait(waiting_for_end)
    alt the program ends itself
        P->>K: EXIT(result)
        K->>K: process_exit(result)
    else the program does something forbidden
        P->>K: exception
        K->>K: exception_report()<br/>process_exit(PROCESS_CRASHED)
    end
    K->>N: thread_exit(): switch_to_next()
    N->>N: free_ended(): frees the stack,<br/>process_thread_ended()
    Note over N: clean_up(): state is ENDED,<br/>unmaps everything, removes all handles,<br/>destroys the address space
    N->>W: thread_wake(waiting_for_end)
    N->>N: releases the reference of the thread
    W->>W: reads the result,<br/>releases its reference
    Note over W: With the last reference gone,<br/>process_destroy() frees the structure.
```

## Threads

The thread with the highest priority always runs. Threads with the same priority take turns of 10 milliseconds.

```mermaid
stateDiagram-v2
    [*] --> Ready: thread_create()
    Ready --> Running: highest priority, first in its queue
    Running --> Ready: timer, thread_yield(), or a more important thread is ready
    Running --> Waiting: thread_wait(queue)
    Waiting --> Ready: thread_wake(queue)
    Running --> Sleeping: thread_sleep()
    Sleeping --> Ready: timer, when the time is over
    Running --> Ended: thread_exit()
    Ended --> [*]: the next thread frees it
```

What a switch to another thread does, in `switch_to_next()`:

```mermaid
flowchart LR
    take["take_next()<br/>first thread of the highest queue"]
    space["arch_space_use()<br/>address space of its process"]
    stack["arch_user_set_stack()<br/>stack for the next entry into the kernel"]
    float["save and load the<br/>floating-point registers"]
    switch["arch_stack_switch()"]
    free["free_ended()<br/>in the new thread"]

    take --> space --> stack --> float --> switch --> free
```

One lock protects the whole kernel. A thread holds it whenever it runs kernel code, and nothing interrupts the holder.

```mermaid
stateDiagram-v2
    direction LR
    Program: Program runs
    Kernel: Kernel code runs
    Idle: CPU sleeps

    Program --> Kernel: system call, interrupt or exception takes the lock
    Kernel --> Program: return releases the lock
    Kernel --> Idle: kernel_wait_for_interrupt() releases the lock
    Idle --> Kernel: an interrupt takes the lock

    note right of Program
        Lock free, interrupts allowed
    end note
    note right of Kernel
        Lock held, interrupts blocked
    end note
```

## Start of the kernel

```mermaid
flowchart TB
    limine["Limine loads the kernel and the files"]
    boot["boot/limine.c<br/>translates everything into boot_info"]
    start["arch_start()<br/>switches to the stack of the kernel"]

    subgraph main["kernel_main()"]
        direction TB
        early["arch_serial_init()<br/>arch_exceptions_init(): GDT, IDT, system calls"]
        screen["screen_init(), welcome_show()"]
        mem["pages_init()<br/>arch_paging_init(): own page tables<br/>pages_add_boot_data()"]
        threads["threads_init(): idle thread"]
        interrupts["arch_interrupts_init(): APIC, timer, keyboard"]
        kthreads["threads: clock, keyboard"]
        first["program_start_first()"]
        exit["thread_exit()"]
        early --> screen --> mem --> threads --> interrupts --> kthreads --> first --> exit
    end

    subgraph program["program_start_first()"]
        direction TB
        create["process_create()"]
        load["elf_load(): memory for each part"]
        files["give_files(): a handle for every other file,<br/>and a list of them"]
        stack["process_add_memory(): stack"]
        run["process_start(): the list is the argument"]
        create --> load --> files --> stack --> run
    end

    starter["starter runs and starts the other files"]

    limine --> boot --> start --> early
    first -.-> create
    run --> starter
```

## Address space

Every process has its own lower half. The upper half is the same in all of them, so that system calls and interrupts find the kernel. Programs cannot access it.

```mermaid
flowchart TB
    subgraph upper["Upper half: kernel, the same in every process"]
        devices["ffffffffc0000000<br/>device registers"]
        stacks["ffffffffa0000000<br/>stacks of threads"]
        code["ffffffff80000000<br/>kernel code and data"]
        all["ffff800000000000<br/>all memory, permanently mapped"]
    end
    subgraph lower["Lower half: this process only"]
        mappings["from 0000000000010000<br/>mappings of memory objects:<br/>code, data, stack"]
        guard["below 0000000000010000<br/>never mapped"]
    end

    objects["memory objects"]
    physical["physical pages"]

    devices ~~~ stacks ~~~ code ~~~ all ~~~ mappings ~~~ guard
    mappings --> objects
    objects --> physical
    all --> physical
```

## Drivers and the supervisor

Each driver is a process of its own, and the supervisor is the program that starts, watches and restarts them ([D11](decisions/D11-driver-model.md)). So far, the supervisor starts programs, learns from the kernel when one ends, and restarts those that have failed. The keyboard driver is the first driver that runs this way. Everything with a dashed border or a dashed arrow is planned.

```mermaid
flowchart TB
    subgraph user["Unprivileged mode"]
        client["program or service<br/>client of the driver"]
        supervisor["supervisor<br/>the first program"]
        events["channel for events<br/>only the supervisor receives"]
        channel["channel of the driver<br/>belongs to the supervisor"]
        driver["driver<br/>a process of its own"]
    end

    subgraph kernel["Larix kernel"]
        watch["end of a process<br/>PROCESS_WATCH"]
        interrupt["interrupt of the device"]
    end

    device["device"]

    supervisor -- "loads, starts, ends" --> driver
    watch -- "notification" --> events
    events -- "receive" --> supervisor
    client -- "call" --> channel
    supervisor -- "call: which version?" --> channel
    supervisor -. "call: still alive?" .-> channel
    channel -- "receive" --> driver
    interrupt -- "notification" --> driver
    driver -- "registers of its own device only" --> device
    device --> interrupt

    classDef planned stroke-dasharray: 5 5
```

Calls go in one direction only: from programs to services to drivers, and from the supervisor to drivers. A driver never calls the supervisor. What it has to report goes into its answers.

### Who holds the channel of a driver

The channel outlives the driver, because the supervisor keeps a handle for it. A new process of the driver receives from the same channel, so the handles of the clients stay valid.

```mermaid
flowchart LR
    subgraph s["supervisor"]
        s_handle["handle<br/>receive, call, give"]
    end
    subgraph d["driver process"]
        d_handle["handle<br/>receive"]
    end
    subgraph c["client"]
        c_handle["handle<br/>call"]
    end
    channel["channel of the driver"]

    s_handle -- "keeps it alive" --> channel
    d_handle -- "ends with the process" --> channel
    c_handle -- "stays valid" --> channel
```

When the driver process disappears, the kernel answers only the calls that this process had already received, with `ERROR_SERVICE_GONE`. Calls that nobody has received yet stay in the channel and wait for the next process.

### A driver crashes and starts again

This is the planned course for a request that can be repeated, such as writing a block to a disk.

```mermaid
sequenceDiagram
    participant C as Client
    participant Ch as Channel of the driver
    participant D1 as Driver, first process
    participant K as Kernel
    participant S as Supervisor
    participant D2 as Driver, second process

    C->>Ch: call: write block 812
    Ch->>D1: received
    Note over D1: crashes
    K-->>C: ERROR_SERVICE_GONE
    K-)S: notification: a process has ended
    S->>K: PROCESS_WAIT
    K-->>S: PROCESS_CRASHED
    Note over S: First crash, so there is no pause.
    S->>D2: create, load the same file, give the<br/>same channel and device, start
    S->>Ch: call: which versions?
    Ch->>D2: received
    D2-->>S: disk 0.1
    Note over C: The request is marked as repeatable,<br/>so the library sends it again.
    C->>Ch: call: write block 812
    Ch->>D2: received
    D2-->>C: done
```

A request that must not happen twice is not sent again. Its caller gets the error.

### Life of a driver, as the supervisor sees it

The supervisor already treats every program in this way, except for the versions, which no program states yet.

```mermaid
stateDiagram-v2
    state "starting" as Starting
    state "running" as Running
    state "waiting for the pause to end" as Pausing
    state "failed" as Failed

    [*] --> Starting
    Starting --> Running: states versions that the supervisor knows
    Starting --> Failed: unknown major version
    Running --> Pausing: has crashed, or was ended because it did not answer
    Pausing --> Starting: the pause is over
    Pausing --> Failed: too many crashes in a short time

    note right of Pausing
        The pause grows with each crash.
    end note
    note right of Failed
        Callers get an error.
        The rest of the system keeps running.
    end note
```
