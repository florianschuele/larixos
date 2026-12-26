// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "channel.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "heap.h"
#include "object.h"
#include "process.h"
#include "syscall.h"
#include "thread.h"

// A thread that waits for a reply. This is on its stack, because it cannot do
// anything else in the meantime.
struct caller {
    struct caller *next;
    struct channel *channel;
    struct process *process;
    unsigned priority; // Of its thread. It rises when someone lends that thread more.
    uint64_t message; // Address in its process. The reply goes there, too.
    uint64_t label;
    uint64_t number; // For the reply.
    const struct handle_table *answered_by; // NULL as long as nobody has received it.
    struct wait_queue thread;
    bool finished;
    int64_t result;
};

struct channel {
    struct object object;
    struct caller *callers; // In the order of their calls.
    struct wait_queue receivers;
    // The thread that has received from this channel last, and the table with its
    // handle. Callers lend it their priority. NULL before the first one and after
    // its end.
    struct thread *server;
    const struct handle_table *server_table;
    size_t receiver_handles;
    uint64_t bits; // From notifications that nobody has received yet.
    uint64_t last_number;
};

enum { HEADER_SIZE = offsetof(struct message, data) };

struct channel *channel_create(void)
{
    struct channel *channel = heap_allocate(sizeof(*channel));
    if (channel != NULL) {
        channel->object = (struct object){.type = OBJECT_CHANNEL, .references = 1};
    }
    return channel;
}

void channel_destroy(struct channel *channel)
{
    heap_free(channel);
}

static void remove_caller(struct channel *channel, const struct caller *caller)
{
    struct caller **place = &channel->callers;
    while (*place != caller) {
        place = &(*place)->next;
    }
    *place = caller->next;
}

// A service is as urgent as its most urgent caller, so that a less urgent program
// that does not wait for it cannot hold that caller up. For this, a caller lends its
// priority to the service for as long as it waits. If the service waits for a reply
// itself, the priority goes on to the service that it has called, and so on, but not
// further than this many steps. That also ends a circle of services that wait for
// each other.
enum { LONGEST_CHAIN = 8 };

static void lend(struct thread *thread, unsigned priority)
{
    for (int step = 0; step < LONGEST_CHAIN && thread != NULL; step++) {
        if (thread_priority(thread) >= priority) {
            return;
        }
        thread_set_priority(thread, priority);
        struct caller *call = thread_call(thread);
        if (call == NULL) {
            return;
        }
        call->priority = priority;
        thread = call->channel->server;
    }
}

// Gives the service of a channel the priority that it has by itself, or the one of
// its most urgent caller if that is higher. Called when a caller is gone.
static void settle(struct channel *channel)
{
    if (channel->server == NULL) {
        return;
    }
    unsigned priority = thread_own_priority(channel->server);
    for (struct caller *caller = channel->callers; caller != NULL; caller = caller->next) {
        if (caller->priority > priority) {
            priority = caller->priority;
        }
    }
    thread_set_priority(channel->server, priority);
}

static void finish(struct channel *channel, struct caller *caller, int64_t result)
{
    remove_caller(channel, caller);
    caller->result = result;
    caller->finished = true;
    thread_wake_first(&caller->thread);
}

// Looks up all handles that a message passes on, before anything happens.
static int64_t check_handles(struct process *from, const struct message *message,
                             struct handle passed[MOST_PASSED_HANDLES])
{
    for (size_t i = 0; i < message->handle_count; i++) {
        int64_t error = handle_to_give(process_handles(from), message->handles[i].number,
                                       message->handles[i].rights,
                                       message->handles[i].label, &passed[i]);
        if (error != 0) {
            return error;
        }
    }
    return 0;
}

// Adds the handles to the table of the receiver, either all of them or none.
static int64_t pass_handles(struct process *to, struct message *message,
                            const struct handle passed[MOST_PASSED_HANDLES])
{
    for (size_t i = 0; i < message->handle_count; i++) {
        int64_t number = process_give(to, &passed[i]);
        if (number < 0) {
            while (i > 0) {
                i--;
                handle_remove(process_handles(to), message->handles[i].number);
            }
            return number;
        }
        message->handles[i].number = (uint64_t)number;
    }
    return 0;
}

struct place {
    struct process *process;
    uint64_t address;
};

// Copies a message from one process to another and passes on its handles. If it fails,
// "receiver_failed" tells which side is the reason.
static int64_t transfer(struct place from, struct place to, uint64_t label,
                        uint64_t number, bool *receiver_failed)
{
    *receiver_failed = false;
    // The copy in the kernel cannot change any more after it has been checked.
    struct message message;
    if (!process_read(from.process, from.address, &message, HEADER_SIZE)) {
        return ERROR_BAD_ADDRESS;
    }
    if (message.size > LARGEST_MESSAGE || message.handle_count > MOST_PASSED_HANDLES) {
        return ERROR_BAD_ARGUMENT;
    }
    if (!process_read(from.process, from.address + HEADER_SIZE, message.data,
                      message.size)) {
        return ERROR_BAD_ADDRESS;
    }
    struct handle passed[MOST_PASSED_HANDLES];
    int64_t error = check_handles(from.process, &message, passed);
    if (error != 0) {
        return error;
    }

    *receiver_failed = true;
    size_t size = HEADER_SIZE + message.size;
    if (!process_can_write(to.process, to.address, size)) {
        return ERROR_BAD_ADDRESS;
    }
    error = pass_handles(to.process, &message, passed);
    if (error != 0) {
        return error;
    }
    message.label = label;
    message.caller = number;
    message.bits = 0;
    process_write(to.process, to.address, &message, size);
    return 0;
}

int64_t channel_call(struct channel *channel, uint64_t label, uint64_t message,
                     uint64_t time_limit)
{
    if (channel->receiver_handles == 0) {
        return ERROR_SERVICE_GONE;
    }
    struct thread *thread = thread_current();
    struct caller me = {.channel = channel,
                        .process = process_current(),
                        .priority = thread_priority(thread),
                        .message = message,
                        .label = label};
    struct caller **end = &channel->callers;
    while (*end != NULL) {
        end = &(*end)->next;
    }
    *end = &me;

    object_keep(&channel->object);
    thread_set_call(thread, &me);
    lend(channel->server, me.priority);
    thread_wake_first(&channel->receivers);
    uint64_t until = thread_deadline(time_limit);
    while (!me.finished) {
        if (!thread_wait_until(&me.thread, until) && !me.finished) {
            remove_caller(channel, &me);
            settle(channel);
            me.result = ERROR_TIME_OVER;
            break;
        }
    }
    thread_set_call(thread, NULL);
    object_release(&channel->object);
    return me.result;
}

// Returns the most urgent caller that nobody has received yet, and among equally
// urgent ones the one that has called first.
static struct caller *next_caller(struct channel *channel)
{
    struct caller *best = NULL;
    for (struct caller *caller = channel->callers; caller != NULL; caller = caller->next) {
        if (caller->answered_by == NULL &&
            (best == NULL || caller->priority > best->priority)) {
            best = caller;
        }
    }
    return best;
}

// Hands the message of the next caller to the current process. Returns false if there
// is none.
static bool receive_call(struct channel *channel, uint64_t message, int64_t *result)
{
    struct caller *caller;
    while ((caller = next_caller(channel)) != NULL) {
        struct place from = {caller->process, caller->message};
        struct place to = {process_current(), message};
        uint64_t number = channel->last_number + 1;
        bool receiver_failed;
        int64_t error = transfer(from, to, caller->label, number, &receiver_failed);
        if (error == 0) {
            channel->last_number = number;
            caller->number = number;
            caller->answered_by = process_handles(process_current());
            *result = RECEIVED_CALL;
            return true;
        }
        if (receiver_failed && error != ERROR_TABLE_FULL) {
            *result = error;
            return true;
        }
        // With a wrong message, only the caller gets an error. The same goes for
        // handles that do not fit, or the service would fail again and again.
        finish(channel, caller, error);
    }
    return false;
}

int64_t channel_receive(struct channel *channel, uint64_t message, uint64_t time_limit)
{
    uint64_t until = thread_deadline(time_limit);
    // From now on, callers lend their priority to this thread.
    channel->server = thread_current();
    channel->server_table = process_handles(process_current());
    for (;;) {
        // Also when a caller has given up, or when another process has received what
        // this thread was woken for.
        settle(channel);
        if (channel->bits != 0) {
            struct message notification = {.bits = channel->bits};
            if (!process_write(process_current(), message, &notification, HEADER_SIZE)) {
                return ERROR_BAD_ADDRESS;
            }
            channel->bits = 0;
            return RECEIVED_NOTIFICATION;
        }
        int64_t result;
        if (receive_call(channel, message, &result)) {
            return result;
        }
        if (!thread_wait_until(&channel->receivers, until)) {
            return ERROR_TIME_OVER;
        }
    }
}

int64_t channel_reply(struct channel *channel, uint64_t number, uint64_t message)
{
    struct process *service = process_current();
    struct caller *caller = channel->callers;
    while (caller != NULL && (caller->answered_by != process_handles(service) ||
                              caller->number != number)) {
        caller = caller->next;
    }
    if (caller == NULL) {
        return ERROR_CALLER_GONE;
    }

    struct place from = {service, message};
    struct place to = {caller->process, caller->message};
    bool receiver_failed;
    int64_t error = transfer(from, to, 0, 0, &receiver_failed);
    if (error != 0 && !receiver_failed) {
        return error; // The caller still waits, so the service can try again.
    }
    finish(channel, caller, error);
    settle(channel);
    return 0;
}

int64_t channel_notify(struct channel *channel, uint64_t bits)
{
    if (channel->receiver_handles == 0) {
        return ERROR_SERVICE_GONE;
    }
    channel->bits |= bits;
    thread_wake_first(&channel->receivers);
    return 0;
}

void channel_receiver_added(struct channel *channel)
{
    channel->receiver_handles++;
}

void channel_receiver_removed(struct channel *channel, const struct handle_table *table,
                              bool last_in_table)
{
    channel->receiver_handles--;
    if (channel->receiver_handles == 0 || (last_in_table && channel->server_table == table)) {
        channel->server = NULL;
        channel->server_table = NULL;
    }
    struct caller *caller = channel->callers;
    while (caller != NULL) {
        struct caller *next = caller->next;
        if (channel->receiver_handles == 0 ||
            (last_in_table && caller->answered_by == table)) {
            finish(channel, caller, ERROR_SERVICE_GONE);
        }
        caller = next;
    }
}
