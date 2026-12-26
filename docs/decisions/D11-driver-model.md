# D11: Driver model

**Date:** 2026-12-24
**Status:** accepted

## Question

Drivers are normal processes (D1, D2). Who restarts them after a failure, what happens to the requests they were working on, and how does a driver say which interface it was built for?

## Options considered

**Noticing a crash**

| Option | For | Against |
|---|---|---|
| **The supervisor waits for the end of each driver, with one thread per driver** | Uses the call that already exists for waiting | A process needs several threads, which is not possible yet |
| **The kernel sends a notification when a process ends** | The supervisor stays a single loop | A new system call and a new source of notifications in the kernel |
| **Clients report a failed call to the supervisor** | No change to the kernel | A driver that nobody uses at the moment stays dead unnoticed |

**A driver that hangs**

| Option | For | Against |
|---|---|---|
| **Not detected** | Nothing to build | Callers only run into their time limit, again and again |
| **The supervisor asks every driver regularly whether it still answers** | A hang is handled like a crash | Every driver has to answer this request, and must never be busy for longer than the time limit |

**How often a driver restarts**

| Option | For | Against |
|---|---|---|
| **Always, at once** | Simple | A driver that crashes while it starts does so in an endless loop |
| **With a growing pause, and giving up after too many crashes** | One broken driver cannot keep the system busy | The device is gone until someone steps in |
| **The same, but the system restarts after giving up** | Right for the disk the system runs from | Wrong for most other devices |

**Reaching a driver after its restart**

| Option | For | Against |
|---|---|---|
| **The channel ends with the driver, and clients ask for a new one** | The driver owns its channel | Every client needs code to connect again |
| **The channel belongs to the supervisor, and each new driver process receives from the same one** | The handles of clients stay valid. Calls that nobody has received yet simply wait | A new driver process knows nothing about the clients of the old one |

**Requests in progress**

| Option | For | Against |
|---|---|---|
| **Always an error** | Simple | Every program has to deal with drivers that restart |
| **Always repeated** | Programs notice nothing | Wrong for requests that must not happen twice |
| **The interface says for each request whether it can be repeated** | Programs notice nothing where that is safe, and get an error where it is not | Every request of every interface has to be classified |

**Stating the version**

| Option | For | Against |
|---|---|---|
| **One number for the whole driver interface** | Simple | A change for one kind of device gives all drivers a new version |
| **A major and a minor number for each interface** | Interfaces change on their own. A mismatch shows when the driver starts | Several numbers to maintain |
| **No numbers, unknown requests return an error** | Most flexible | Hard to say whether a driver fits a system |

**Support for old versions**

| Option | For | Against |
|---|---|---|
| **A major version is removed only by a recorded decision** | Old drivers keep working (D1) | The work grows with every major version |
| **The current and the previous major version** | The work has a limit | Old drivers stop working at some time |
| **Decided when version 1 is frozen** | Nothing to keep to yet | The design goal stays vague until then |

**The first drivers**

| Option | For | Against |
|---|---|---|
| **Separate files, loaded by the boot loader** | Works already for the first programs | The boot loader has to load several files |
| **One bundle that the supervisor unpacks** | One file for the boot loader | Needs a format and a tool |
| **Built into the supervisor** | Nothing to load | Drivers are no longer files of their own that can be kept and run on a later system |

## Decision

1. The supervisor starts every driver. When a driver ends, the kernel sends a notification into a channel of the supervisor.
2. The supervisor calls every driver regularly with a time limit. A driver that does not answer is ended and handled like one that has crashed. For this, the kernel gets a call that ends another process.
3. A crashed driver starts again, after a pause that grows with each crash. After too many crashes in a short time the device counts as failed: its callers get an error, and the rest of the system keeps running. The pauses and the limit are settings of the supervisor.
4. The channel of a driver belongs to the supervisor, which keeps a handle that allows receiving. Each new process of the driver receives from the same channel, so the handles of its clients stay valid.
5. The description of an interface (D10) says for each request whether it can be repeated. The generated code on the side of the caller repeats these after a restart. All others return an error.
6. Each interface has its own version with a major and a minor number: one for each kind of device, and one between drivers and the supervisor. A minor version only adds, a major one can change anything. A driver states its versions in the answer to the first call of the supervisor, which refuses a major version that it does not know.
7. All interfaces have version 0 and can change at any time, until version 1 is frozen after phase 10. From then on, a major version is removed only by a recorded decision.
8. The boot loader loads the first drivers as separate files, like the first programs.

Addition (2026-12-26): a service that does not answer the supervisor can be waiting for the service below it. So the supervisor first ends the one that this service calls, whose new process gets the request again, and ends the service itself only if it still does not answer at the next check. Before, it ended the service that waited, again and again, and the one that caused it stayed. The other choices were a longer time limit for services that call others, or services that answer the supervisor while they wait.

## Why

- Notifications already tell a driver about interrupts and never block the sender (D10). With one more source, the supervisor waits in a single place for everything that concerns it, and needs neither several threads nor locks.
- A hang is as common as a crash. Calls have time limits, so asking costs little.
- The kernel already answers a call with an error when the process that received it disappears, and leaves calls that nobody has received yet in the channel. A channel that outlives the driver needs no change to the kernel.
- Whether a request can be repeated is a property of the request. Recording it once in the description keeps the rule out of every program.
- A keyboard and a disk have little in common. Separate versions let one interface change without touching the drivers of the other.
- Several different drivers have to use an interface before its weak points show. Until then, no version is promised.

## What this makes harder

- The kernel has to remember who wants to know about the end of a process, and this must not take longer with more processes (D18).
- The supervisor calls drivers, so a driver must never call the supervisor (D10). What it wants to report goes into its answers or into notifications.
- A driver has to answer the supervisor within the time limit, even while it works on a long request.
- A new driver process starts without the state of the old one. Whatever it needs to continue has to be kept by its clients or by the device.
- A request that was carried out, but whose reply was lost, is carried out again. Only requests for which this does no harm can be marked as repeatable.
- While a driver restarts, its callers wait. Their time limits have to be longer than a restart.
- When the supervisor itself fails, nobody restarts anything. It has to stay small.
- After version 1, every major version that was ever published has to be kept working and tested.

## Reconsider if

- Our own boot loader (D5) is easier to write for a single file. Then the first drivers move into a bundle.
- Old major versions hold back the design. Removing one is possible, by a recorded decision.
- Asking every driver regularly takes a noticeable part of the supervisor's time. Drivers can then report by notification that they are alive.
