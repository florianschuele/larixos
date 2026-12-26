// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A program in C that uses the C library of LarixOS, and nothing of the kernel
// directly. The shell starts it from the disk in the test of the shell.

#include <errno.h>
#include <fcntl.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static void say(const char *text)
{
    write(STDOUT_FILENO, text, strlen(text));
}

static void expect(int right, const char *what)
{
    if (!right) {
        say("cdemo: WRONG RESULT for ");
        puts(what);
        exit(EXIT_FAILURE);
    }
}

// Whether a file has exactly this content.
static int contains(const char *path, const char *content)
{
    char buffer[64];
    int file = open(path, O_RDONLY);
    if (file < 0) {
        return 0;
    }
    ssize_t count = read(file, buffer, sizeof buffer);
    close(file);
    return count == (ssize_t)strlen(content) && memcmp(buffer, content, strlen(content)) == 0;
}

static void replace(const char *path, const char *content)
{
    int file = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    expect(file > STDERR_FILENO, "creating a file");
    expect(write(file, content, strlen(content)) == (ssize_t)strlen(content), "writing");
    expect(close(file) == 0, "closing");
}

int main(int count, char *arguments[])
{
    for (int i = 0; i < count; i++) {
        say("cdemo: argument ");
        putchar('0' + i);
        say(" is ");
        puts(arguments[i]);
    }
    expect(arguments[count] == NULL, "the end of the arguments");

    expect(contains("/hello.txt", "Hello from a file.\n"), "reading a file");
    replace("/notes/from-c", "a longer text that goes away\n");
    replace("/notes/from-c", "written in C\n");
    expect(contains("/notes/from-c", "written in C\n"), "replacing a file");
    expect(open("/missing", O_RDONLY) == -1 && errno == ENOENT, "a missing file");
    expect(open("/notes", O_RDONLY) == -1 && errno == EISDIR, "opening a directory");
    expect(close(12) == -1 && errno == EBADF, "closing a number without a file");

    char directory[32];
    expect(chdir("/notes") == 0, "changing the directory");
    expect(getcwd(directory, sizeof directory) == directory, "asking for the directory");
    expect(strcmp(directory, "/notes") == 0, "the name of the directory");
    expect(getcwd(directory, 6) == NULL && errno == ERANGE, "a buffer that is too small");
    expect(contains("from-c", "written in C\n"), "a path in the current directory");

    int ends[2];
    char buffer[16];
    expect(pipe(ends) == 0, "creating a pipe");
    expect(write(ends[1], "through", 7) == 7, "writing into a pipe");
    expect(read(ends[0], buffer, sizeof buffer) == 7, "reading from a pipe");
    expect(memcmp(buffer, "through", 7) == 0, "what came out of the pipe");
    expect(close(ends[1]) == 0 && close(ends[0]) == 0, "closing a pipe");

    // The other program starts in the current directory of this one.
    char *for_ls[] = {"ls", "../scripts", NULL};
    pid_t child = 0;
    int status = -1;
    expect(posix_spawn(&child, "/bin/ls", NULL, NULL, for_ls, NULL) == 0, "starting a program");
    expect(waitpid(child, &status, 0) == child, "waiting for a program");
    expect(WIFEXITED(status) && WEXITSTATUS(status) == 0, "the result of a program");
    expect(posix_spawn(&child, "/bin/missing", NULL, NULL, for_ls, NULL) == ENOENT,
           "starting a missing program");
    expect(waitpid(child, &status, 0) == -1 && errno == ECHILD, "waiting for nothing");

    puts("cdemo: everything works");
    return 3;
}
