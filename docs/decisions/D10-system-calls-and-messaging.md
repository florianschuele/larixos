# D10: System calls and messaging

**Date:** 2026-12-23
**Status:** accepted

## Question

How do processes exchange messages, and how do they call the kernel?

## Options considered

**Delivery of messages**

| Option | For | Against |
|---|---|---|
| **Synchronous only** | Fast, the kernel stores nothing | A driver that waits for a message cannot notice an interrupt |
| **Asynchronous only** | Nobody has to wait | The kernel needs buffers, limits and rules for overload |
| **Synchronous calls and notifications** | Fast and simple, and covers interrupts | A slow service blocks its callers |

**Large data**

| Option | For | Against |
|---|---|---|
| **Always copied** | Simple | Slow for disks and networks |
| **Small messages copied, large data in shared memory** | Fast for both | Both sides have to agree on who may write when |

**System calls**

| Option | For | Against |
|---|---|---|
| **Each call waits until it is done** | Easy to understand | Several operations at once need several threads |
| **Shared request queues** | Very fast with many requests | Hard to get right and to secure |

**Description of message contents**

| Option | For | Against |
|---|---|---|
| **Structures written by hand in C and Rust** | Quick to start | Both versions can drift apart |
| **Own description language that generates both** | One source, versions can be checked | The generator has to be built |
| **An existing format** | Mature | A large dependency at the core of the system |

## Decision

1. A call sends a message and waits for the reply. Notifications are separate: they only say that something has happened, carry no content and never block the sender. Interrupts reach drivers as notifications.
2. Small messages are copied by the kernel. Large data goes through shared memory, and access to it is passed on as a right in a message (D9).
3. System calls wait until they are done.
4. Message contents are written by hand at first. Before the driver interface is drafted in phase 6, a small description language replaces this.

## Why

- With synchronous calls, the kernel knows who waits for whom. A service can run at the priority of its caller (D7).
- If a service crashes during a call, its caller gets an error at once and does not wait forever.
- The kernel does not look into messages, so their description can change without a change to the kernel.

## What this makes harder

- A slow service blocks its callers. Calls need a time limit, and busy services need several threads.
- Two processes that call each other would wait forever. Calls have to go in one direction, from programs to services to drivers. The way back uses notifications.

## Reconsider if

- Many small requests spend a noticeable part of their time entering the kernel. Request queues can be added with shared memory and notifications.
