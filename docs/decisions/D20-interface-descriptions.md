# D20: Descriptions of interfaces

**Date:** 2026-12-24
**Status:** accepted

## Question

The contents of messages are described in an own language, and the code for them is generated (D10). What does a description look like, how are messages laid out, and what is generated?

## Options considered

**Form of a description**

| Option | For | Against |
|---|---|---|
| **An own small text format** | Reads like the interface it describes, and needs no code from outside | A parser has to be written |
| **A common data format such as TOML or JSON** | No parser to write | More noise in the files, and a parser from outside in the build |
| **Rust code with special marks** | Nothing new for Rust | Other languages have to read Rust |

**Layout of messages**

| Option | For | Against |
|---|---|---|
| **The number of the request, then fields of fixed size at fixed positions** | Smallest and fastest | A request can never get another field |
| **Every field carries a number and a size** | Fields can be added | Larger messages, and more code for every call |

**What a minor version can add**

| Option | For | Against |
|---|---|---|
| **Requests only** | A request never changes, which a tool can check | A request that needs one more value becomes a new request |
| **Requests, and fields at the end of old requests** | More room to grow | Both sides have to cope with shorter and longer messages |

**Generated code for a service**

| Option | For | Against |
|---|---|---|
| **The functions that the service has to provide, and the loop that calls them** | A service cannot forget a request or mix up a reply | Services that need another kind of loop have to wait for the generator |
| **Only the types of the messages** | More freedom | Every service repeats the same loop, with its own mistakes |

**When the code is generated**

| Option | For | Against |
|---|---|---|
| **During the build** | The description is the only source | The generated code is not visible in the repository |
| **By hand, and committed** | Visible in reviews | Can get out of step with its description |

## Decision

1. A description is a text file in an own small format, one file for each interface. The format is explained in [interfaces/README.md](../../interfaces/README.md).
2. A message starts with the number of the request, and a reply with a result. The fields follow at fixed positions. All kinds of values have a fixed size (D4).
3. A new minor version only adds requests. Everything else needs a new major version (D11).
4. For a service, the tool generates the functions it has to provide and the loop that receives a request, calls the right function and replies. For callers, it generates one function for each request.
5. The code is generated during the build and is not part of the repository.

Three things follow from earlier decisions:

- The tool is a Rust program that runs on the computer that builds LarixOS. It generates Rust, and C once something needs it (D13).
- A request that is marked as repeatable is sent again when the service disappears while it works on it (D11).
- Every service answers request 0 by itself, with its version. This is also what the supervisor asks a driver (D11).

A request can be marked as one that waits. The service then answers it later, when it has what the caller wants, and the caller waits in its call until then. The alternative, a request that never waits and a notification to the caller, can be added as further requests where a program has to wait for several things at once.

## Why

- A fixed layout needs no code that looks for fields. The round trip of a message is the figure that everything else depends on (D10).
- "An old request never changes" is a rule that a tool can check, by comparing a description with the one of the version before.
- A loop that is the same in every service is the place where later changes go once: answering callers in the order of their priority (D18), and deciding which requests to repeat.
- A second copy of an interface, written by hand or committed, is where the two sides start to differ.

## What this makes harder

- A request that turns out to need another value has to be replaced by a new one, and the old one stays for the rest of the major version.
- Data of varying length and handles are not possible yet. They need new kinds of values in the tool. Until then, larger data travels in pieces that fit into a message, such as single blocks of a disk.
- At most eight callers can wait for a later answer of one service. The service keeps a copy of the request of each one.
- If a caller stops waiting because its time limit is over, the service does not notice. The answer that was meant for it is lost.
- The loop of a service uses two system calls for each request, where one would be enough. This has to be measured before many requests go through it.
- Whoever reads the code of a service does not see the loop, only the functions that it calls.

## Reconsider if

- Requests are replaced so often that old ones pile up. Then fields at the end of a request can be allowed.
- Decoding messages takes a noticeable part of the round trip. The layout can then match the structures of the programs, so that nothing has to be decoded.
