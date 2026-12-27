// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The first program of the system. It starts all other programs that the boot loader
//! has loaded, and learns from the kernel when one of them ends.
//!
//! A program that ends with the result 0 has finished. Every other end is a failure:
//! the program starts again, after a pause that grows with each failure. After too many
//! failures in a short time, it stays off, and the rest of the system keeps running.
//!
//! A program that offers an interface to others gets its channel from the supervisor,
//! which keeps it across restarts. The supervisor asks such a program regularly
//! whether it still answers, and ends it if it does not.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::cell::{Cell, OnceCell};
use core::time::Duration;

use interfaces::supervisor::ProcessReply;
use larix::println;
use larix::protocol::{self, CallError, Text};
use larix::{BootFile, Channel, End, Error, LoadError, Message, Process, Program, Received};
use larix::{DeviceMemory, Interrupts, Memory, Ports, Rights, ScreenLayout};

larix::main!(main);

/// One bit of a notification stands for each program.
const MOST_PROGRAMS: usize = 64;

/// A program that fails this often within this time is not started again.
const MOST_FAILURES: u32 = 5;
const FAILURE_TIME: Duration = Duration::from_secs(60);

/// The pause after the second failure. It doubles with each further one.
const FIRST_PAUSE: Duration = Duration::from_millis(100);

/// The supervisor has the highest priority, 31. The programs that it starts get a
/// lower one, so that none of them can keep the supervisor from ending it. All get
/// the same one for now.
const PROGRAM_PRIORITY: u8 = 16;

/// What a program gets besides its own memory. Which program gets what is a fixed
/// list for now. Later, it will come from what the machine reports about itself.
struct Plan {
    name: &'static str,
    /// The first port of its device, and how many there are.
    ports: Option<(u16, u16)>,
    /// The interrupt lines of its devices.
    lines: &'static [u8],
    /// The major version of the interface that it offers to others.
    serves: Option<u16>,
    /// The names of the programs whose interfaces it uses, and the labels of its
    /// handles. A label tells that program who calls. With 0, there is none.
    calls: &'static [(&'static str, u64)],
    /// The programs that it can notify, and cannot call. It gets a handle for the
    /// first one of them that is there: the window service takes the place of the
    /// console where both exist.
    notifies: &'static [&'static str],
    /// The PCI device that it drives: the numbers of its maker and of the product,
    /// and how much memory the device gets to read and write by itself.
    device: Option<(u16, u16, usize)>,
    /// Whether it can ask the supervisor to end other programs.
    ends_others: bool,
    /// Whether it is a program for the person at the console. It then gets what such
    /// programs expect at their first six places: the console as its input, its
    /// output and its place for errors, the file service, the pipe service, and the
    /// supervisor itself, which it can ask to switch the machine off. It can give all
    /// of them on to the programs that it starts.
    at_console: bool,
    /// Whether it starts again when it has finished, like the shell at the console.
    stays_on: bool,
    /// Whether it is the driver for the screen. It gets the memory of the screen as
    /// its last handle, and the layout of the screen as its arguments.
    screen: bool,
}

/// For the driver of the keyboard controller, this label marks a caller that asks
/// for the mouse.
const FOR_MOUSE: u64 = 1;

/// For the bus driver for PCI, this label marks a caller that can only look at the
/// list of devices.
const ONLY_LOOKING: u64 = u64::MAX;

/// The name of a file in the image that is a setting and not a program: with it,
/// all text is in the fixed font and none in the font with outlines (D16). The
/// automatic tests read the fixed font from pictures of the screen. The window
/// service gets the same word as an argument.
const FIXED_FONT: &str = "fixed-font";

/// The label of the handle for the window service that only the desktop gets. With
/// it, the window service lets a program have a bar, list all windows and choose
/// the active one.
const DESKTOP: u64 = u64::MAX;

/// The disk of a virtual machine, as the virtio standard names it.
const VIRTUAL_DISK: (u16, u16, usize) = (0x1af4, 0x1042, 256 * 1024);

/// The first interrupt line that is not a wire. A device on such a line interrupts by
/// sending a message.
const FIRST_MESSAGE_LINE: u8 = 16;

const PLANS: [Plan; 34] = [
    Plan {
        name: "pci",
        ports: Some((0xcf8, 8)),
        lines: &[],
        serves: Some(interfaces::pci::MAJOR),
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "disk",
        ports: None,
        lines: &[FIRST_MESSAGE_LINE],
        serves: Some(interfaces::disk::MAJOR),
        calls: &[],
        notifies: &[],
        device: Some(VIRTUAL_DISK),
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "files",
        ports: None,
        lines: &[],
        serves: Some(interfaces::files::MAJOR),
        calls: &[("disk", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "pipes",
        ports: None,
        lines: &[],
        serves: Some(interfaces::pipes::MAJOR),
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "hardware",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("pci", ONLY_LOOKING)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "keyboard",
        ports: Some((0x60, 5)),
        lines: &[1, 12],
        serves: Some(interfaces::keyboard::MAJOR),
        calls: &[],
        notifies: &["windows", "console"],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "console",
        ports: None,
        lines: &[],
        serves: Some(interfaces::console::MAJOR),
        calls: &[("keyboard", 0), ("display", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "display",
        ports: None,
        lines: &[],
        serves: Some(interfaces::display::MAJOR),
        calls: &[],
        notifies: &["windows", "console"],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: true,
    },
    Plan {
        name: "keys",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("keyboard", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    // Programs that only tests use.
    Plan {
        name: "reader",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("files", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "keeper",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("files", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "copier",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("files", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "breaker",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: true,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "reopener",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("files", 0)],
        notifies: &[],
        device: None,
        ends_others: true,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "piper",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("pipes", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "liner",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("console", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "launcher",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: true,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "shell",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: true,
        stays_on: true,
        screen: false,
    },
    Plan {
        name: "scripter",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: true,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "relay",
        ports: None,
        lines: &[],
        serves: Some(interfaces::relay::MAJOR),
        calls: &[("fragile", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "chain",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("relay", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "pointer",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("display", 0), ("keyboard", FOR_MOUSE)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: true,
        screen: false,
    },
    Plan {
        name: "windows",
        ports: None,
        lines: &[],
        serves: Some(interfaces::windows::MAJOR),
        calls: &[("display", 0), ("keyboard", 0), ("keyboard", FOR_MOUSE)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "painter-a",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("windows", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "painter-b",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("windows", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "shaker",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: true,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "terminal",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: true,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "form",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("windows", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        // So that it does not count as a program that does one piece of work,
        // for whose end the programs at the console wait.
        stays_on: true,
        screen: false,
    },
    Plan {
        name: "clock",
        ports: Some((0x70, 2)),
        lines: &[],
        serves: Some(interfaces::clock::MAJOR),
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "today",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("clock", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "desktop",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("windows", DESKTOP), ("clock", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: true,
        stays_on: true,
        screen: false,
    },
    Plan {
        name: "blocks",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("disk", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "fragile",
        ports: None,
        lines: &[],
        serves: Some(interfaces::fragile::MAJOR),
        calls: &[],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
    Plan {
        name: "tester",
        ports: None,
        lines: &[],
        serves: None,
        calls: &[("fragile", 0)],
        notifies: &[],
        device: None,
        ends_others: false,
        at_console: false,
        stays_on: false,
        screen: false,
    },
];

/// How long a program that offers an interface has to answer when the supervisor
/// asks it, and how often the supervisor asks.
const ANSWER_TIME: Duration = Duration::from_secs(1);

/// A PCI device has up to this many areas of registers.
const PCI_AREAS: u8 = 6;
const TIME_BETWEEN_CHECKS: Duration = Duration::from_secs(1);

/// What the supervisor needs to start a program.
struct System {
    /// The kernel sends a notification into this channel when a program ends.
    events: Channel,
    /// All devices. Each driver gets only its own part of them.
    ports: Ports,
    lines: Interrupts,
    memory: DeviceMemory,
    /// The screen, once its driver has started the first time: its memory and its
    /// layout, or nothing if the machine has no screen. The kernel gives the screen
    /// away when it is asked, and draws on it no more.
    screen: OnceCell<Option<(Memory, ScreenLayout)>>,
    /// The boot loader has loaded a file with the name `FIXED_FONT`: all text is
    /// shown in the fixed font. The window service is told so.
    fixed_font: bool,
    /// The channels of the programs that offer an interface, in the order of `PLANS`.
    /// They belong to the supervisor, so they outlive a restart of their program, and
    /// the handles of its callers stay valid.
    channels: [Option<Channel>; PLANS.len()],
}

impl System {
    /// The plan for a program and its place in the list, if it has one.
    fn plan(name: &str) -> Option<(usize, &'static Plan)> {
        PLANS.iter().enumerate().find(|(_, plan)| plan.name == name)
    }

    /// The screen, which is taken from the kernel at the first question.
    fn screen(&self) -> Option<&(Memory, ScreenLayout)> {
        self.screen
            .get_or_init(|| self.memory.take_screen().ok())
            .as_ref()
    }

    fn channel(&self, name: &str) -> Option<&Channel> {
        self.channels[Self::plan(name)?.0].as_ref()
    }

    /// Gives the driver of a PCI device what it needs besides its interrupt line and
    /// its channel: the bus driver, memory for the device, and the registers of the
    /// device. Returns false if the machine has no such device.
    fn give_device(
        &self,
        process: &Process,
        (maker, product, buffer): (u16, u16, usize),
    ) -> Result<bool, CallError> {
        let Some(channel) = self.channel("pci") else {
            return Ok(false);
        };
        let calling = Channel::from(channel.handle().copy(Rights::CALL)?);
        let bus = interfaces::pci::Client::with_limit(calling, ANSWER_TIME);
        let mut found = None;
        for index in 0..bus.count()? {
            let device = bus.device(index)?;
            if device.found && (device.maker, device.product) == (maker, product) {
                found = Some(index);
                break;
            }
        }
        let Some(index) = found else {
            return Ok(false);
        };
        // The label tells the bus driver which device this driver may use.
        process.give_labelled(channel, Rights::CALL, u64::from(index) + 1)?;
        let buffer = self.memory.buffer(buffer)?;
        let for_device = Rights::READ | Rights::WRITE | Rights::ADDRESS;
        process.give(buffer.handle(), for_device)?;
        for area in 0..PCI_AREAS {
            let registers = bus.registers(index, area)?;
            if registers.size != 0 {
                let memory = self.memory.registers(registers.address, registers.size)?;
                process.give(memory.handle(), Rights::READ | Rights::WRITE)?;
            }
        }
        Ok(true)
    }

    /// Gives a new process what its plan lists. A program expects its handles in this
    /// order: what a program at the console gets, ports, interrupt lines, own channel, channel of the program it calls,
    /// channel of the program it notifies, channel of the supervisor, and then what the
    /// driver of a PCI device gets. Returns false if its device is missing.
    fn give(&self, name: &str, process: &Process) -> Result<bool, Error> {
        let Some((_, plan)) = Self::plan(name) else {
            return Ok(true);
        };
        if plan.at_console {
            let rights = Rights::CALL | Rights::GIVE;
            for service in ["console", "console", "console", "files", "pipes"] {
                if let Some(channel) = self.channel(service) {
                    process.give(channel.handle(), rights)?;
                }
            }
            process.give_labelled(&self.events, rights, AT_CONSOLE)?;
            // The last one, so that the places before it are the same on a system
            // without windows.
            if let Some(channel) = self.channel("windows") {
                process.give(channel.handle(), rights)?;
            }
        }
        // This program does not keep the handles for the device: a line is free
        // again only when no handle for it is left.
        if let Some((first, count)) = plan.ports {
            let ports = self.ports.part(first, count)?;
            process.give(ports.handle(), Rights::READ | Rights::WRITE)?;
        }
        for &line in plan.lines {
            let line = self.lines.line(line)?;
            process.give(line.handle(), Rights::CONTROL)?;
        }
        if let Some(channel) = self.channel(name) {
            // With the last two rights, a service can make handles for its callers.
            let rights = Rights::RECEIVE | Rights::NOTIFY | Rights::CALL | Rights::GIVE;
            process.give(channel.handle(), rights)?;
        }
        // Where there are windows, the screen belongs to the window service. The
        // console then shows its text on the serial port only, as it does without
        // a driver for the screen. The screen is the last service that it calls, so
        // the places of its other handles stay.
        let has_windows = self.channel("windows").is_some();
        for &(service, label) in plan.calls {
            if has_windows && name == "console" && service == "display" {
                continue;
            }
            if let Some(channel) = self.channel(service) {
                match label {
                    0 => process.give(channel.handle(), Rights::CALL)?,
                    label => process.give_labelled(channel, Rights::CALL, label)?,
                };
            }
        }
        let watcher = plan
            .notifies
            .iter()
            .find_map(|watcher| self.channel(watcher));
        if let Some(channel) = watcher {
            process.give(channel.handle(), Rights::NOTIFY)?;
        }
        // The supervisor receives requests in the channel in which the kernel reports
        // the end of programs.
        if plan.ends_others {
            process.give(self.events.handle(), Rights::CALL)?;
        }
        if plan.screen {
            let Some((memory, _)) = self.screen() else {
                return Ok(false);
            };
            let rights = Rights::READ | Rights::WRITE | Rights::GIVE;
            process.give(memory.handle(), rights)?;
        }
        match plan.device.map(|device| self.give_device(process, device)) {
            None | Some(Ok(true)) => Ok(true),
            Some(Ok(false)) => Ok(false),
            Some(Err(CallError::Kernel(error))) => Err(error),
            Some(Err(_)) => Err(Error::Unknown),
        }
    }

    /// Asks a program for the version of its interface: after its start, and then
    /// again and again to see whether it still answers. A program that does not is
    /// ended. Returns false if it offers another major version than its callers
    /// expect.
    fn right_version(&self, name: &str, process: &Process) -> Result<bool, Error> {
        let (Some((_, plan)), Some(channel)) = (Self::plan(name), self.channel(name)) else {
            return Ok(true);
        };
        match (protocol::version(channel, Some(ANSWER_TIME)), plan.serves) {
            (Ok((major, _)), Some(expected)) if major == expected => Ok(true),
            (Ok((major, minor)), _) => {
                println!("supervisor: {name} offers version {major}.{minor} of its interface");
                process.end()?;
                Ok(false)
            }
            // It counts as failed and starts again, like after a crash.
            (Err(error), _) => {
                println!("supervisor: {name} does not answer: {error}");
                process.end()?;
                Ok(true)
            }
        }
    }

    /// Closes the channel of a program that will not run again. Its callers get an
    /// error from now on, and do not wait forever.
    fn give_up(&mut self, name: &str) {
        if let Some((place, _)) = Self::plan(name) {
            self.channels[place] = None;
        }
    }
}

enum State {
    /// It is a program for the person at the console, and starts when the programs
    /// that only do one piece of work have ended. Its prompt then comes after their
    /// messages.
    Waiting,
    Running(Process),
    /// It has failed, and starts again at this time since the start of the system.
    Paused(Duration),
}

/// A program that the supervisor looks after.
struct Child {
    file: BootFile,
    /// The kernel sends this bit when the process ends.
    bit: u64,
    state: State,
    /// The service did not answer, and the one that it calls was ended in its place.
    /// If it still does not answer at the next check, it is ended itself.
    blamed_below: bool,
    /// The supervisor has ended the process, and the kernel has not reported its end
    /// yet. That comes a moment later. Until then, nobody asks the process whether
    /// it still answers: it would look as if it hung.
    ending: Cell<bool>,
    /// How often it has failed since the time in `first_failure`.
    failures: u32,
    first_failure: Duration,
}

impl Child {
    /// Starts a file for the first time. Returns `None` if that is not possible.
    fn new(file: BootFile, system: &System, bit: u64) -> Option<Child> {
        let process = start(&file, system, bit)?;
        Some(Child {
            file,
            bit,
            state: State::Running(process),
            blamed_below: false,
            ending: Cell::new(false),
            failures: 0,
            first_failure: Duration::ZERO,
        })
    }

    /// A program that starts later, see `State::Waiting`.
    fn waiting(file: BootFile, bit: u64) -> Child {
        Child {
            file,
            bit,
            state: State::Waiting,
            blamed_below: false,
            ending: Cell::new(false),
            failures: 0,
            first_failure: Duration::ZERO,
        }
    }

    /// Whether it neither offers an interface, nor is a program at the console, nor
    /// stays on. Such a program does one piece of work and ends.
    fn works_once(&self) -> bool {
        System::plan(self.file.name())
            .is_none_or(|(_, plan)| plan.serves.is_none() && !plan.at_console && !plan.stays_on)
    }

    /// Takes note that the process has ended. Returns whether the program will run
    /// again.
    fn ended(&mut self) -> Result<bool, Error> {
        let State::Running(process) = &self.state else {
            return Ok(true);
        };
        let end = process.wait()?;
        self.ending.set(false);
        let name = self.file.name();
        println!("supervisor: {name} {end}");
        if end == End::Exit(0) {
            let stays_on = System::plan(name).is_some_and(|(_, plan)| plan.stays_on);
            if stays_on {
                println!("supervisor: {name} starts again at once");
                self.state = State::Paused(larix::now());
            }
            return Ok(stays_on);
        }

        let now = larix::now();
        if now.saturating_sub(self.first_failure) > FAILURE_TIME {
            self.failures = 0;
        }
        if self.failures == 0 {
            self.first_failure = now;
        }
        self.failures += 1;
        if self.failures == MOST_FAILURES {
            println!("supervisor: {name} has failed {MOST_FAILURES} times and stays off");
            return Ok(false);
        }

        // No pause after the first failure, then 100 ms, 200 ms, 400 ms and so on.
        let pause = match self.failures {
            1 => Duration::ZERO,
            failures => FIRST_PAUSE * 2u32.pow(failures - 2),
        };
        if pause.is_zero() {
            println!("supervisor: {name} starts again at once");
        } else {
            println!(
                "supervisor: {name} starts again in {} ms",
                pause.as_millis()
            );
        }
        self.state = State::Paused(now + pause);
        Ok(true)
    }

    /// Starts the program again if its pause is over. Returns false if that fails.
    fn resume(&mut self, system: &System) -> bool {
        match self.state {
            State::Paused(until) if until <= larix::now() => {
                let Some(process) = start(&self.file, system, self.bit) else {
                    return false;
                };
                self.state = State::Running(process);
                true
            }
            _ => true,
        }
    }

    /// How long its pause still lasts, if it has one.
    fn pause_left(&self) -> Option<Duration> {
        match self.state {
            State::Paused(until) => Some(until.saturating_sub(larix::now())),
            State::Running(_) | State::Waiting => None,
        }
    }
}

/// The label of the handle of a program at the console. With it, a program can ask
/// to switch the machine off, to list the processes and to end one of them. A handle
/// without a label can also end a program by its name.
const AT_CONSOLE: u64 = 1;

/// The requests of the programs that can ask the supervisor for something.
struct Requests<'a> {
    children: &'a [Option<Child>],
    /// With it, the kernel tells about all processes and ends each one.
    ports: &'a Ports,
    /// The label of the handle that the caller has used.
    label: u64,
    /// Whether somebody has asked to switch the machine off.
    shut_down: bool,
}

impl interfaces::supervisor::Service for Requests<'_> {
    fn caller(&mut self, label: u64) {
        self.label = label;
    }

    fn shut_down(&mut self) -> bool {
        self.shut_down = true;
        true
    }

    fn process(&mut self, after: u64) -> ProcessReply {
        let mut reply = ProcessReply {
            found: false,
            number: 0,
            priority: 0,
            memory: 0,
            time: 0,
            name: Text::new("").unwrap_or_else(|| unreachable!()),
        };
        if let Ok(Some(process)) = self.ports.process_after(after) {
            reply = ProcessReply {
                found: true,
                number: process.number,
                priority: process.priority,
                memory: process.memory,
                time: process.time.as_nanos() as u64,
                name: Text::new(process.name()).unwrap_or(reply.name),
            };
        }
        reply
    }

    fn end_process(&mut self, number: u64) -> bool {
        self.ports.end_process(number).is_ok()
    }

    fn end(&mut self, name: Text<32>) -> bool {
        if self.label != 0 {
            return false;
        }
        let running = self.children.iter().flatten().find_map(|child| {
            match (&child.state, child.file.name() == name.as_str()) {
                (State::Running(process), true) => Some((child, process)),
                _ => None,
            }
        });
        // The kernel reports the end like every other one, and the program starts
        // again from there.
        running.is_some_and(|(child, process)| {
            let ended = process.end().is_ok();
            child.ending.set(ended);
            ended
        })
    }
}

fn main() {
    if let Err(error) = run() {
        println!("supervisor: stopped, because {error}");
    }
}

fn run() -> Result<(), Error> {
    let mut system = System {
        events: Channel::create()?,
        ports: Ports::all(),
        lines: Interrupts::all(),
        memory: DeviceMemory::all(),
        screen: OnceCell::new(),
        fixed_font: false,
        channels: [const { None }; PLANS.len()],
    };
    for (place, plan) in system.channels.iter_mut().zip(&PLANS) {
        if plan.serves.is_some() {
            *place = Some(Channel::create()?);
        }
    }
    // A program whose file is missing offers nothing. Without its channel, its
    // callers get an error, and do not wait for an answer that never comes.
    let mut files = [const { None }; MOST_PROGRAMS];
    let mut present = [false; PLANS.len()];
    for (place, file) in files.iter_mut().zip(larix::boot_files()?) {
        // Not a program, but a setting.
        if file.name() == FIXED_FONT {
            system.fixed_font = true;
            continue;
        }
        if let Some((plan, _)) = System::plan(file.name()) {
            present[plan] = true;
        }
        *place = Some(file);
    }
    for (channel, present) in system.channels.iter_mut().zip(present) {
        if !present {
            *channel = None;
        }
    }

    let mut children = [const { None }; MOST_PROGRAMS];
    for (number, (place, file)) in children.iter_mut().zip(files).enumerate() {
        let Some(file) = file else {
            continue;
        };
        let plan = System::plan(file.name());
        if plan.is_some_and(|(_, plan)| plan.at_console) {
            *place = Some(Child::waiting(file, 1 << number));
            continue;
        }
        *place = Child::new(file, &system, 1 << number);
        if let (None, Some((channel, _))) = (&place, plan) {
            system.channels[channel] = None;
        }
    }

    start_waiting(&mut children, &mut system);

    let mut message = Message::new();
    let mut next_check = larix::now() + TIME_BETWEEN_CHECKS;
    while children.iter().any(Option::is_some) {
        // Waits for the end of a program, but not longer than the shortest pause, and
        // not longer than until the next check.
        let until_check = next_check.saturating_sub(larix::now());
        let shortest_pause = (0..children.len())
            .filter(|&index| !waits_for_paused(&children, index))
            .filter_map(|index| children[index].as_ref().and_then(Child::pause_left))
            .min();
        let limit = shortest_pause.map_or(until_check, |pause| pause.min(until_check));
        let bits = match system.events.receive(&mut message, Some(limit)) {
            Ok(Received::Notification(bits)) => bits,
            Ok(Received::Call(caller)) => {
                let mut requests = Requests {
                    children: &children,
                    ports: &system.ports,
                    label: 0,
                    shut_down: false,
                };
                interfaces::supervisor::answer_call(&mut requests, &mut message, caller)?;
                if requests.shut_down {
                    return Err(shut_down(&children, &system));
                }
                0
            }
            Err(Error::TimeOver) => 0,
            Err(error) => return Err(error),
        };
        for place in &mut children {
            let Some(child) = place else {
                continue;
            };
            if bits & child.bit != 0 && !child.ended()? {
                system.give_up(child.file.name());
                *place = None;
            }
        }
        // A program whose pause is over starts again, but not while a service that
        // it calls has a pause: its first request would wait for that one, and the
        // supervisor would wait for its first answer meanwhile and start nothing.
        // When one has started, those that call it can start in the next round.
        let mut started = true;
        while started {
            started = false;
            for index in 0..children.len() {
                if waits_for_paused(&children, index) {
                    continue;
                }
                let Some(child) = &mut children[index] else {
                    continue;
                };
                let paused = matches!(child.state, State::Paused(_));
                if !child.resume(&system) {
                    system.give_up(child.file.name());
                    children[index] = None;
                } else if paused && matches!(child.state, State::Running(_)) {
                    started = true;
                }
            }
        }
        start_waiting(&mut children, &mut system);
        // A program that hangs is ended here. It then counts as failed, like after a
        // crash, when the kernel reports its end.
        if larix::now() >= next_check {
            for index in 0..children.len() {
                check(&mut children, index, &system)?;
            }
            next_check = larix::now() + TIME_BETWEEN_CHECKS;
        }
    }
    println!("supervisor: all programs have ended");
    Ok(())
}

/// Ends all programs and switches the machine off. Returns only if that did not
/// work, with the reason.
fn shut_down(children: &[Option<Child>], system: &System) -> Error {
    println!("supervisor: shutting down");
    // Every write to a file is on the disk when it is answered, so nothing is lost
    // when the programs end in the middle of their work.
    for child in children.iter().flatten() {
        if let State::Running(process) = &child.state {
            let _ = process.end();
        }
    }
    for child in children.iter().flatten() {
        if let State::Running(process) = &child.state {
            let _ = process.wait();
        }
    }
    system.ports.power_off()
}

/// Whether a service that this program calls has a pause after a failure.
fn waits_for_paused(children: &[Option<Child>], index: usize) -> bool {
    let paused = |name: &str| {
        children
            .iter()
            .flatten()
            .any(|child| child.file.name() == name && matches!(child.state, State::Paused(_)))
    };
    children[index]
        .as_ref()
        .and_then(|child| System::plan(child.file.name()))
        .is_some_and(|(_, plan)| plan.calls.iter().any(|(service, _)| paused(service)))
}

/// Looks whether a program that offers an interface still answers, and ends the one
/// that is in the way if it does not.
///
/// A service that calls one that has a pause after a failure is not asked. It may
/// wait for that one, and goes on when it runs again.
///
/// A service that waits for an answer of the service that it calls cannot answer
/// either. So the first time, the supervisor ends the one below. Its new process
/// gets the request again, and the service that waited can go on. A service that
/// still does not answer at the next check hangs by itself and is ended.
fn check(children: &mut [Option<Child>], index: usize, system: &System) -> Result<(), Error> {
    let running = |name: &str| {
        children.iter().position(|child| {
            child.as_ref().is_some_and(|child| {
                child.file.name() == name && matches!(child.state, State::Running(_))
            })
        })
    };
    let Some(child) = &children[index] else {
        return Ok(());
    };
    let State::Running(process) = &child.state else {
        return Ok(());
    };
    if child.ending.get() || waits_for_paused(children, index) {
        return Ok(());
    }
    let name = child.file.name();
    let (Some((_, plan)), Some(channel)) = (System::plan(name), system.channel(name)) else {
        return Ok(());
    };
    let Err(error) = protocol::version(channel, Some(ANSWER_TIME)) else {
        if let Some(child) = &mut children[index] {
            child.blamed_below = false;
        }
        return Ok(());
    };
    println!("supervisor: {name} does not answer: {error}");

    let below = plan.calls.first().and_then(|(service, _)| running(service));
    match below
        .filter(|_| !child.blamed_below)
        .map(|below| &children[below])
    {
        Some(Some(Child {
            state: State::Running(below),
            file,
            ending,
            ..
        })) => {
            println!(
                "supervisor: {} is ended, because {name} waits for it",
                file.name()
            );
            below.end()?;
            ending.set(true);
            if let Some(child) = &mut children[index] {
                child.blamed_below = true;
            }
        }
        // It then counts as failed, like after a crash, when the kernel reports its
        // end.
        _ => {
            process.end()?;
            child.ending.set(true);
        }
    }
    Ok(())
}

/// Starts the programs for the person at the console, once no program is left that
/// only does one piece of work.
fn start_waiting(children: &mut [Option<Child>], system: &mut System) {
    let working = |child: &Child| child.works_once() && !matches!(child.state, State::Waiting);
    if children.iter().flatten().any(working) {
        return;
    }
    for place in children {
        let Some(child) = place else {
            continue;
        };
        if !matches!(child.state, State::Waiting) {
            continue;
        }
        match start(&child.file, system, child.bit) {
            Some(process) => child.state = State::Running(process),
            None => {
                system.give_up(child.file.name());
                *place = None;
            }
        }
    }
}

/// A number as text, for an argument of a program.
struct Number {
    digits: [u8; 10],
    start: usize,
}

impl Number {
    fn new(mut value: u32) -> Number {
        let mut number = Number {
            digits: [b'0'; 10],
            start: 10,
        };
        loop {
            number.start -= 1;
            number.digits[number.start] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                return number;
            }
        }
    }

    fn text(&self) -> &str {
        core::str::from_utf8(&self.digits[self.start..]).unwrap_or("0")
    }
}

/// Loads a file as a program and lets it run. The bit comes back in a notification when
/// the program ends. Returns `None` after reporting why it cannot start.
fn start(file: &BootFile, system: &System, bit: u64) -> Option<Process> {
    let load = || -> Result<Option<Process>, LoadError> {
        let mut program = Program::load(file.name(), file.memory(), file.size())?;
        if !system.give(file.name(), program.process())? {
            println!("supervisor: {} has no device", file.name());
            return Ok(None);
        }
        let is_display = System::plan(file.name()).is_some_and(|(_, plan)| plan.screen);
        if let (true, Some((_, layout))) = (is_display, system.screen()) {
            // The driver gets the layout of the screen as numbers in its arguments.
            let numbers = [
                layout.width,
                layout.height,
                layout.stride,
                layout.red_shift.into(),
                layout.green_shift.into(),
                layout.blue_shift.into(),
            ]
            .map(Number::new);
            let mut arguments = [file.name(); 7];
            for (argument, number) in arguments[1..].iter_mut().zip(&numbers) {
                *argument = number.text();
            }
            program.set_arguments("/", &arguments)?;
        }
        if file.name() == "windows" && system.fixed_font {
            program.set_arguments("/", &[file.name(), FIXED_FONT])?;
        }
        program.process().set_priority(PROGRAM_PRIORITY)?;
        program.process().watch(&system.events, bit)?;
        let process = program.start()?;
        // With the wrong version, it stays off. That was reported already.
        Ok(system
            .right_version(file.name(), &process)?
            .then_some(process))
    };
    match load() {
        Ok(process) => process,
        Err(error) => {
            println!("supervisor: {} cannot start: {error}", file.name());
            None
        }
    }
}
