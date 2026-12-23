// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Channels carry messages from programs to a service, and its replies back. A caller
// waits for the reply. Notifications go the same way, but without waiting. All
// functions need the kernel lock.

#ifndef LARIX_CHANNEL_H
#define LARIX_CHANNEL_H

#include <stdbool.h>
#include <stdint.h>

#include "object.h"

struct channel;

// Creates a channel with one reference. Returns NULL if there is not enough memory.
struct channel *channel_create(void);

// These do the work of the system calls with the same names, for the current
// process. The label is the one of the handle that was used.
int64_t channel_call(struct channel *channel, uint64_t label, uint64_t message,
                     uint64_t time_limit);
int64_t channel_receive(struct channel *channel, uint64_t message, uint64_t time_limit);
int64_t channel_reply(struct channel *channel, uint64_t caller, uint64_t message);
int64_t channel_notify(struct channel *channel, uint64_t bits);

// Called when a process gets or loses a handle that allows receiving. When the last
// one in its table is gone, the process will never answer what it has received.
void channel_receiver_added(struct channel *channel);
void channel_receiver_removed(struct channel *channel, const struct handle_table *table,
                              bool last_in_table);

// Called when nothing refers to the channel any more.
void channel_destroy(struct channel *channel);

#endif
