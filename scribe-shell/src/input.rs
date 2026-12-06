use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::unix::io::AsRawFd;
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
pub enum PenTool {
    Pen,
    Eraser,
}

#[derive(Debug, Clone, Copy)]
pub enum InputEvent {
    PenDown { x: i32, y: i32, pressure: f32, tool: PenTool },
    PenMove { x: i32, y: i32, pressure: f32, tool: PenTool },
    PenUp,
    FingerTap { x: i32, y: i32 },
    FingerSwipe { dx: i32, dy: i32, start_x: i32, start_y: i32 },
    PowerButton,
}

// Linux input_event (32-bit ARMv7 & 64-bit x86_64 safe via libc::timeval)
#[repr(C)]
#[derive(Clone, Copy)]
struct RawInputEvent {
    time: libc::timeval,
    type_: u16,
    code: u16,
    value: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct InputAbsinfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;

const SYN_REPORT: u16 = 0;

const KEY_POWER: u16 = 116;
const BTN_TOOL_PEN: u16 = 320;
const BTN_TOOL_RUBBER: u16 = 321;
const BTN_TOUCH: u16 = 330;
const BTN_STYLUS: u16 = 331;
const BTN_STYLUS2: u16 = 332;

const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_PRESSURE: u16 = 0x18;
const ABS_MT_SLOT: u16 = 0x2f;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_POSITION_Y: u16 = 0x36;

// _IOC(_IOC_READ, 'E', nr, size)
const fn eviocgname(len: usize) -> libc::c_ulong {
    ((2u32 << 30) | ((len as u32) << 16) | (0x45u32 << 8) | 0x06) as libc::c_ulong
}

const fn eviocgabs(abs: u16) -> libc::c_ulong {
    ((2u32 << 30) | ((std::mem::size_of::<InputAbsinfo>() as u32) << 16) | (0x45u32 << 8) | (0x40 + abs as u32))
        as libc::c_ulong
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DevKind {
    Stylus,
    Touch,
    Power,
}

struct EvDevice {
    file: File,
    kind: DevKind,
    swap_xy: bool,
    invert_x: bool,
    invert_y: bool,
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
    max_pressure: i32,
    // Live frame state
    raw_x: i32,
    raw_y: i32,
    raw_p: i32,
    touching: bool,
    was_touching: bool,
    eraser: bool,
    side_btn: bool,
    hovering: bool,
    mt_slot: i32,
    mt_active: bool,
    palm_rejected: bool,
    touch_start: Option<(i32, i32)>,
    touch_last: Option<(i32, i32)>,
}

impl EvDevice {
    fn map_coords(&self, screen_w: i32, screen_h: i32) -> (i32, i32) {
        let span_x = (self.max_x - self.min_x).max(1) as f32;
        let span_y = (self.max_y - self.min_y).max(1) as f32;
        let mut nx = ((self.raw_x - self.min_x) as f32 / span_x).clamp(0.0, 1.0);
        let mut ny = ((self.raw_y - self.min_y) as f32 / span_y).clamp(0.0, 1.0);
        if self.swap_xy {
            std::mem::swap(&mut nx, &mut ny);
        }
        if self.invert_x {
            nx = 1.0 - nx;
        }
        if self.invert_y {
            ny = 1.0 - ny;
        }
        (
            (nx * (screen_w - 1) as f32).round() as i32,
            (ny * (screen_h - 1) as f32).round() as i32,
        )
    }
}

pub struct InputManager {
    devices: Vec<EvDevice>,
    screen_w: i32,
    screen_h: i32,
    last_pen_activity: Option<Instant>,
}

impl InputManager {
    pub fn open(screen_w: i32, screen_h: i32) -> Self {
        let mut devices = Vec::new();
        let mut found_stylus_custom = false;

        // First check if Kindle Scribe's `stylus-custom` (pre-scaled!) exists
        for idx in 0..10 {
            let path = format!("/dev/input/event{idx}");
            let Ok(file) = OpenOptions::new().read(true).open(&path) else {
                continue;
            };
            let name = read_dev_name(file.as_raw_fd());
            if name.to_ascii_lowercase().contains("stylus-custom") {
                found_stylus_custom = true;
            }
        }

        for idx in 0..10 {
            let path = format!("/dev/input/event{idx}");
            let Ok(file) = OpenOptions::new().read(true).open(&path) else {
                continue;
            };
            let fd = file.as_raw_fd();
            unsafe {
                let flags = libc::fcntl(fd, libc::F_GETFL);
                libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
            let name = read_dev_name(fd);
            let lower = name.to_ascii_lowercase();

            let kind = if lower.contains("stylus-custom") {
                Some(DevKind::Stylus)
            } else if !found_stylus_custom && (lower.contains("wacom") || lower.contains("stylus")) {
                Some(DevKind::Stylus)
            } else if lower.contains("pt_mt") || lower.contains("touch") || lower.contains("goodix") {
                Some(DevKind::Touch)
            } else if lower.contains("pwrkey") || lower.contains("power") {
                Some(DevKind::Power)
            } else {
                None
            };

            let Some(kind) = kind else { continue };

            let (abs_x, abs_y) = if kind == DevKind::Touch {
                let ax = read_abs(fd, ABS_MT_POSITION_X).unwrap_or_else(|| read_abs(fd, ABS_X).unwrap_or_default());
                let ay = read_abs(fd, ABS_MT_POSITION_Y).unwrap_or_else(|| read_abs(fd, ABS_Y).unwrap_or_default());
                (ax, ay)
            } else {
                let ax = read_abs(fd, ABS_X).unwrap_or_else(|| read_abs(fd, ABS_MT_POSITION_X).unwrap_or_default());
                let ay = read_abs(fd, ABS_Y).unwrap_or_else(|| read_abs(fd, ABS_MT_POSITION_Y).unwrap_or_default());
                (ax, ay)
            };
            let abs_p = read_abs(fd, ABS_PRESSURE).unwrap_or_default();

            let min_x = abs_x.minimum;
            let max_x = if abs_x.maximum > abs_x.minimum { abs_x.maximum } else { screen_w - 1 };
            let min_y = abs_y.minimum;
            let max_y = if abs_y.maximum > abs_y.minimum { abs_y.maximum } else { screen_h - 1 };

            // On Kindle Scribe raw WacomDigitizer, sensor X is often the long edge
            // while framebuffer is portrait (1860x2480); stylus-custom is already portrait.
            let raw_landscape = (max_x - min_x) > (max_y - min_y);
            let screen_portrait = screen_h > screen_w;
            let swap_xy = kind == DevKind::Stylus && !lower.contains("stylus-custom") && raw_landscape && screen_portrait;

            eprintln!(
                "hermes-shell: input {} `{}` kind={:?} x={}..{} y={}..{} swap={}",
                path, name, kind, min_x, max_x, min_y, max_y, swap_xy
            );

            devices.push(EvDevice {
                file,
                kind,
                swap_xy,
                invert_x: false,
                invert_y: false,
                min_x,
                max_x,
                min_y,
                max_y,
                max_pressure: abs_p.maximum.max(1),
                raw_x: 0,
                raw_y: 0,
                raw_p: 0,
                touching: false,
                was_touching: false,
                eraser: false,
                side_btn: false,
                hovering: false,
                mt_slot: 0,
                mt_active: false,
                palm_rejected: false,
                touch_start: None,
                touch_last: None,
            });
        }

        Self {
            devices,
            screen_w,
            screen_h,
            last_pen_activity: None,
        }
    }

    pub fn reset_after_resume(&mut self) {
        // Re-open all evdev nodes fresh in case kernel suspend reset touch/stylus drivers,
        // then drain any stale pre-suspend bytes.
        let fresh = Self::open(self.screen_w, self.screen_h);
        if !fresh.devices.is_empty() {
            self.devices = fresh.devices;
        }
        for dev in &mut self.devices {
            dev.touching = false;
            dev.was_touching = false;
            dev.mt_active = false;
            dev.hovering = false;
            dev.touch_start = None;
            dev.touch_last = None;
            let mut drain = [0u8; 512];
            while dev.file.read(&mut drain).map(|n| n > 0).unwrap_or(false) {}
        }
        self.last_pen_activity = None;
    }

    pub fn poll_events(&mut self, timeout_ms: i32) -> Vec<InputEvent> {
        let mut out = Vec::new();
        if self.devices.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(timeout_ms.max(10) as u64));
            return out;
        }

        let mut fds: Vec<libc::pollfd> = self
            .devices
            .iter()
            .map(|d| libc::pollfd {
                fd: d.file.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();

        let rc = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
        if rc <= 0 {
            return out;
        }

        let mut buf = [0u8; std::mem::size_of::<RawInputEvent>() * 64];
        let ev_sz = std::mem::size_of::<RawInputEvent>();

        for (i, pfd) in fds.iter().enumerate() {
            if (pfd.revents & libc::POLLIN) == 0 {
                continue;
            }
            let dev = &mut self.devices[i];
            while let Ok(n) = dev.file.read(&mut buf) {
                if n < ev_sz {
                    break;
                }
                let count = n / ev_sz;
                for k in 0..count {
                    let ev: RawInputEvent = unsafe {
                        std::ptr::read_unaligned(buf.as_ptr().add(k * ev_sz) as *const RawInputEvent)
                    };
                    match dev.kind {
                        DevKind::Power => {
                            if ev.type_ == EV_KEY && ev.code == KEY_POWER && ev.value == 1 {
                                out.push(InputEvent::PowerButton);
                            }
                        }
                        DevKind::Stylus => {
                            match ev.type_ {
                                EV_ABS => match ev.code {
                                    ABS_X | ABS_MT_POSITION_X => dev.raw_x = ev.value,
                                    ABS_Y | ABS_MT_POSITION_Y => dev.raw_y = ev.value,
                                    ABS_PRESSURE => dev.raw_p = ev.value,
                                    ABS_MT_TRACKING_ID => {
                                        dev.touching = ev.value >= 0;
                                    }
                                    _ => {}
                                },
                                EV_KEY => match ev.code {
                                    BTN_TOOL_PEN => {
                                        dev.hovering = ev.value != 0;
                                        if ev.value != 0 {
                                            dev.eraser = false;
                                        }
                                    }
                                    BTN_TOOL_RUBBER => {
                                        dev.hovering = ev.value != 0;
                                        dev.eraser = ev.value != 0;
                                    }
                                    BTN_STYLUS | BTN_STYLUS2 => {
                                        dev.side_btn = ev.value != 0;
                                    }
                                    BTN_TOUCH => {
                                        dev.touching = ev.value != 0;
                                    }
                                    _ => {}
                                },
                                EV_SYN if ev.code == SYN_REPORT => {
                                    if dev.hovering || dev.touching {
                                        self.last_pen_activity = Some(Instant::now());
                                    }
                                    let tool = if dev.eraser || dev.side_btn {
                                        PenTool::Eraser
                                    } else {
                                        PenTool::Pen
                                    };
                                    let (x, y) = dev.map_coords(self.screen_w, self.screen_h);
                                    let pressure = (dev.raw_p as f32 / dev.max_pressure as f32).clamp(0.15, 1.0);
                                    if dev.touching && !dev.was_touching {
                                        out.push(InputEvent::PenDown { x, y, pressure, tool });
                                    } else if dev.touching && dev.was_touching {
                                        out.push(InputEvent::PenMove { x, y, pressure, tool });
                                    } else if !dev.touching && dev.was_touching {
                                        out.push(InputEvent::PenUp);
                                    }
                                    dev.was_touching = dev.touching;
                                }
                                _ => {}
                            }
                        }
                        DevKind::Touch => {
                            match ev.type_ {
                                EV_ABS => match ev.code {
                                    ABS_MT_SLOT => dev.mt_slot = ev.value,
                                    ABS_MT_POSITION_X | ABS_X if dev.mt_slot == 0 => dev.raw_x = ev.value,
                                    ABS_MT_POSITION_Y | ABS_Y if dev.mt_slot == 0 => dev.raw_y = ev.value,
                                    ABS_MT_TRACKING_ID if dev.mt_slot == 0 => {
                                        dev.mt_active = ev.value >= 0;
                                    }
                                    _ => {}
                                },
                                EV_KEY if ev.code == BTN_TOUCH => {
                                    dev.mt_active = ev.value != 0;
                                }
                                EV_SYN if ev.code == SYN_REPORT => {
                                    // Latched hardware palm rejection: if pen was active within 550ms
                                    // during touch-down or move, latch palm_rejected until finger lifts
                                    // so lifting a resting palm never fires phantom taps or swipes.
                                    let pen_recent = self
                                        .last_pen_activity
                                        .map(|t| t.elapsed().as_millis() < 550)
                                        .unwrap_or(false);
                                    let pos = dev.map_coords(self.screen_w, self.screen_h);
                                    if dev.mt_active {
                                        if pen_recent {
                                            dev.palm_rejected = true;
                                        }
                                        if dev.touch_start.is_none() {
                                            dev.touch_start = Some(pos);
                                        }
                                        dev.touch_last = Some(pos);
                                    } else {
                                        let suppressed = dev.palm_rejected || pen_recent;
                                        dev.palm_rejected = false;
                                        if let (Some(start), Some(end)) = (dev.touch_start.take(), dev.touch_last.take()) {
                                            if !suppressed {
                                                let dx = end.0 - start.0;
                                                let dy = end.1 - start.1;
                                                if dx.abs() > 55 || dy.abs() > 55 {
                                                    out.push(InputEvent::FingerSwipe {
                                                        dx,
                                                        dy,
                                                        start_x: start.0,
                                                        start_y: start.1,
                                                    });
                                                } else {
                                                    out.push(InputEvent::FingerTap { x: end.0, y: end.1 });
                                                }
                                            }
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        out
    }
}

fn read_dev_name(fd: libc::c_int) -> String {
    let mut name = [0u8; 128];
    let rc = unsafe { libc::ioctl(fd, eviocgname(name.len()) as _, name.as_mut_ptr()) };
    if rc < 0 {
        return String::new();
    }
    let nul = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    String::from_utf8_lossy(&name[..nul]).to_string()
}

fn read_abs(fd: libc::c_int, code: u16) -> Option<InputAbsinfo> {
    let mut info = InputAbsinfo::default();
    let rc = unsafe { libc::ioctl(fd, eviocgabs(code) as _, &mut info) };
    if rc < 0 { None } else { Some(info) }
}
