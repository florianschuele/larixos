# D12: File system

**Date:** 2026-12-25
**Status:** accepted

## Question

Which format is on the disk, where does the code for it run, when is written data safe, and what does a program hold while it has a file open?

## Options considered

**Format on the disk**

| Option | For | Against |
|---|---|---|
| **FAT32** | Smallest. Every system can read it | No owners, permissions or links |
| **ext2** | Owners, permissions and links, as Unix programs expect them. Well documented. Tools on other systems can create and check disks | About twice the code of FAT32. Nothing protects it when the machine stops in the middle of a change |
| **An own simple format** | Fits the system exactly | Needs own tools to create, check and inspect disks |
| **An own format that never overwrites data** | Snapshots and going back to an older state | A large project by itself |

**Place of the code**

| Option | For | Against |
|---|---|---|
| **Inside the file service** | Fewest messages for each access | A bug in the code for one format stops the whole file service, until the supervisor has restarted it |
| **A process of its own for each format** | A bug in one format leaves the others running | One more process between a program and the disk, and one more interface |

**When a write is done**

| Option | For | Against |
|---|---|---|
| **When the data is on the disk** | Written data survives the end of the disk driver or of the machine | Every write waits for the disk |
| **When the file service has the data in memory** | Fast | The data of the last moments can be lost, and programs need a request that makes it safe |

**An open file**

| Option | For | Against |
|---|---|---|
| **A number, valid on the connection of one program** | Simple to describe | Giving an open file to another program needs a special request |
| **A handle of its own** | Can be given to another program like every other right (D9) | Descriptions of interfaces need handles as a kind of value |

## Decision

1. The first format is ext2.
2. The code for it is a part of the file service. It is a library of its own, so that it can be tested without the rest of the system.
3. A write is done when the data is on the disk.
4. A program gets a handle for each file it opens.

Three additions for writing (2026-12-25):

5. Files and directories are created and removed by requests of their own, with a path. Creating fails if the name exists, and returns the open file. The other choice was a set of flags for the request that opens a file.
6. A program says when it opens a file whether it wants to write, and the handle remembers that. A program can therefore hand on a file that the receiver can only read (D9). The other choice was that every handle allows writing.
7. A file cannot be removed as long as it is open. The other choices were to remove the name at once and the content with the last handle, as Unix does, or to let the handles stop working.
8. After a restart of the file service, the handles for open files stand for nothing, and programs open their files again. The library for Unix programs will hide this. The other choice was that the file service writes down which files are open, and reads that after its restart.
9. Pipes are in a service of their own, with the same requests for reading, writing and closing as files. A failure of the file service then leaves the pipes alone. The other choices were pipes inside the file service, or in the kernel.

## Why

- A Unix-like system needs what ext2 stores. With FAT32, owners and permissions would have to be kept somewhere else.
- A disk that our code has written can be checked by a tool that we have not written. No own format offers that.
- With one format, a second process would cost a hop for every access and protect nothing yet.
- Writes that wait for the disk are the simple case, and the one that has to be right first. The fast case can be added on top.
- A shell that sends the output of a program into a file gives that program an open file. With handles, this needs nothing special.

## What this makes harder

- Changing a file takes several writes to the disk. If the machine stops between them, the disk can be left in a state that a check has to repair.
- Writing is slow until data can stay in memory for a while.
- The file service loses what it knows about open files when it is restarted. Programs then have to open their files again.
- The code for the format is written from its published description. The Linux source for it is under the GPL and is not used as a source (see the licence section of the README).

## Reconsider if

- Programs that are ported need to remove files that are open, as Unix allows. Temporary files often work like that.
- A second format is added. Then each format gets a process of its own.
- The time that writes take holds back the programs that matter.
- Repairing the disk after a stop becomes a real problem. A format that never overwrites data avoids it.
