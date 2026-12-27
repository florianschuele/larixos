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
#include <sys/stat.h>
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

    replace("before", "moves\n");
    expect(rename("before", "from-c") == 0, "giving a file another name");
    expect(contains("from-c", "moves\n") && open("before", O_RDONLY) == -1, "the new name");
    replace("from-c", "written in C\n");
    expect(rename("missing", "x") == -1, "another name for nothing");

    expect(mkdir("from-c-directory", 0755) == 0, "creating a directory");
    replace("from-c-directory/inside", "x");
    expect(rmdir("from-c-directory") == -1, "removing a directory that is not empty");
    expect(unlink("from-c-directory/inside") == 0, "removing a file");
    expect(rmdir("from-c-directory") == 0, "removing an empty directory");
    expect(unlink("from-c-directory/inside") == -1, "removing a file twice");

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

    // The printf family: numbers in several forms, padding, a star for the width,
    // and a buffer that is too small.
    char text[64];
    int length = snprintf(text, sizeof text, "%d|%5s|%-4x|%03u|%c|%ld|%%|%#X|%*d|%.2s", -42, "ab",
                          255U, 7U, 'z', 1234567890123L, 255U, 4, 9, "xyz");
    expect(strcmp(text, "-42|   ab|ff  |007|z|1234567890123|%|0XFF|   9|xy") == 0, "a format");
    expect(length == (int)strlen(text), "the length of a formatted text");
    expect(snprintf(text, 4, "%s", "too long") == 8, "the length of a text without room");
    expect(strcmp(text, "too") == 0, "a text that is cut off");
    expect(snprintf(NULL, 0, "%+d %p", 5, (void *)0x1000) == 9, "a length without a buffer");
    expect(printf("cdemo: %s has %d arguments\n", arguments[0], count) == 29, "printf");
    expect(dprintf(STDERR_FILENO, "cdemo: %s\n", "to the place for errors") == 31, "dprintf");
    expect(dprintf(12, "nothing") == -1 && errno == EBADF, "dprintf without a file");

    puts("cdemo: everything works");
    return 3;
}
