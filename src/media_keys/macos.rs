use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{bail, ensure, Result};
use objc::rc::autoreleasepool;
use objc::{class, msg_send, sel, sel_impl};

use crate::listener::{BoundedKeySender, KeyEvent};

type NativeRef = *mut c_void;

const SYSTEM_DEFINED: u32 = 14;
const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: extern "C" fn(NativeRef, u32, NativeRef, NativeRef) -> NativeRef,
        user_info: NativeRef,
    ) -> NativeRef;
    fn CGEventTapEnable(tap: NativeRef, enable: bool);
    fn CGEventTapIsEnabled(tap: NativeRef) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFMachPortCreateRunLoopSource(
        allocator: NativeRef,
        port: NativeRef,
        order: isize,
    ) -> NativeRef;
    fn CFMachPortInvalidate(port: NativeRef);
    fn CFRunLoopGetCurrent() -> NativeRef;
    fn CFRunLoopAddSource(run_loop: NativeRef, source: NativeRef, mode: NativeRef);
    fn CFRunLoopRemoveSource(run_loop: NativeRef, source: NativeRef, mode: NativeRef);
    fn CFRunLoopRunInMode(mode: NativeRef, seconds: f64, return_after_source: bool) -> i32;
    fn CFRelease(value: NativeRef);
    static kCFRunLoopDefaultMode: NativeRef;
}

struct Context {
    sender: BoundedKeySender,
    port: NativeRef,
    recovery_failed: AtomicBool,
}

pub(super) struct Tap {
    port: NativeRef,
    source: NativeRef,
    run_loop: NativeRef,
    context: Box<Context>,
}

impl Tap {
    pub(super) fn open(sender: BoundedKeySender) -> Result<Self> {
        let mut tap = Self {
            port: std::ptr::null_mut(),
            source: std::ptr::null_mut(),
            run_loop: unsafe { CFRunLoopGetCurrent() },
            context: Box::new(Context {
                sender,
                port: std::ptr::null_mut(),
                recovery_failed: AtomicBool::new(false),
            }),
        };
        unsafe {
            tap.port = CGEventTapCreate(
                1, // kCGSessionEventTap
                0, // kCGHeadInsertEventTap
                1, // kCGEventTapOptionListenOnly
                1u64 << SYSTEM_DEFINED,
                callback,
                (&mut *tap.context as *mut Context).cast(),
            );
            ensure!(!tap.port.is_null(), "event tap creation failed");
            tap.context.port = tap.port;
            tap.source = CFMachPortCreateRunLoopSource(std::ptr::null_mut(), tap.port, 0);
            ensure!(
                !tap.source.is_null(),
                "event tap run-loop source creation failed"
            );
            CFRunLoopAddSource(tap.run_loop, tap.source, kCFRunLoopDefaultMode);
            CGEventTapEnable(tap.port, true);
            ensure!(
                CGEventTapIsEnabled(tap.port),
                "event tap could not be enabled"
            );
        }
        Ok(tap)
    }
}

impl super::Tap for Tap {
    fn poll(&mut self) -> Result<()> {
        // A timed activation makes stop durable even before the first run-loop
        // activation, without sharing native pointers or adding a polling thread.
        let result =
            autoreleasepool(|| unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.1, false) });
        ensure!(
            !self.context.recovery_failed.load(Ordering::Acquire),
            "disabled event tap could not be re-enabled"
        );
        if result == 1 || result == 2 {
            bail!("event tap run loop ended unexpectedly");
        }
        Ok(())
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        // This runs on the callback's own thread after the loop returns. Context
        // remains alive until invalidation, source removal and releases finish.
        unsafe {
            if !self.port.is_null() {
                CFMachPortInvalidate(self.port);
            }
            if !self.source.is_null() {
                CFRunLoopRemoveSource(self.run_loop, self.source, kCFRunLoopDefaultMode);
                CFRelease(self.source);
            }
            if !self.port.is_null() {
                CFRelease(self.port);
            }
        }
    }
}

extern "C" fn callback(
    _proxy: NativeRef,
    event_type: u32,
    event: NativeRef,
    user_info: NativeRef,
) -> NativeRef {
    if user_info.is_null() {
        return event;
    }
    unsafe {
        let context = &*user_info.cast::<Context>();
        if matches!(
            event_type,
            TAP_DISABLED_BY_TIMEOUT | TAP_DISABLED_BY_USER_INPUT
        ) {
            CGEventTapEnable(context.port, true);
            if !CGEventTapIsEnabled(context.port) {
                context.recovery_failed.store(true, Ordering::Release);
            }
            return event;
        }
        if event_type != SYSTEM_DEFINED || event.is_null() {
            return event;
        }
        let ns_event: NativeRef = msg_send![class!(NSEvent), eventWithCGEvent: event];
        if ns_event.is_null() {
            return event;
        }
        let subtype: i16 = msg_send![ns_event as *mut objc::runtime::Object, subtype];
        if subtype != 8 {
            return event;
        }
        let data: i64 = msg_send![ns_event as *mut objc::runtime::Object, data1];
        let flags = (data & 0xFF00) >> 8;
        if (flags & 0x0A) == 0 || (flags & 0x01) != 0 {
            return event;
        }
        let Some(name) = media_key_to_name((data >> 16) & 0xFF) else {
            return event;
        };
        let _ = context.sender.try_send(KeyEvent {
            key_name: name,
            timestamp: Instant::now(),
        });
    }
    event
}

fn media_key_to_name(code: i64) -> Option<&'static str> {
    match code {
        0 => Some("F12"),
        1 => Some("F11"),
        2 => Some("F2"),
        3 => Some("F1"),
        7 => Some("F10"),
        9 => Some("F3"),
        10 => Some("F4"),
        16 => Some("F8"),
        17 => Some("F9"),
        18 => Some("F7"),
        20 => Some("F5"),
        21 => Some("F6"),
        22 => Some("F5"),
        _ => None,
    }
}
