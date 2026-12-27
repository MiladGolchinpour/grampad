//! Windows: Precision Touchpads, read through Raw Input.
//!
//! The touchpad's own HID descriptor lists every value it can report. If pressure or force is
//! in that list, it is read. If it is not, there is no weight for any program to find.
use super::{Contact, Force, Link};
use crate::hid::{self, Range};
use std::collections::BTreeMap;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The fields of one finger slot in the report.
#[derive(Clone, Copy, Default)]
struct Slot {
    link: u16,
    x: Range,
    y: Range,
    pressure: Option<Range>,
}

struct Pad {
    handle: HANDLE,
    /// u64 storage so the driver's blob is aligned.
    preparsed: Vec<u64>,
    slots: Vec<Slot>,
    /// Link collection and range of the whole-pad force field, if there is one.
    mechanical: Option<(u16, Range)>,
    facts: Vec<String>,
    force: Force,
    aspect: f32,
}

impl Pad {
    fn data(&self) -> PHIDP_PREPARSED_DATA {
        self.preparsed.as_ptr() as PHIDP_PREPARSED_DATA
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// HID values narrower than 32 bits arrive without their sign.
fn signed(raw: u32, r: &Range) -> i32 {
    if r.logical.0 >= 0 {
        return raw as i32;
    }
    let span = (r.logical.1 as i64 - r.logical.0 as i64) as u64;
    let bits = 64 - span.leading_zeros();
    if bits >= 32 { raw as i32 } else { ((raw << (32 - bits)) as i32) >> (32 - bits) }
}

unsafe fn value_caps(kind: HIDP_REPORT_TYPE, count: u16, data: PHIDP_PREPARSED_DATA) -> Vec<HIDP_VALUE_CAPS> {
    let mut n = count;
    let mut v = vec![HIDP_VALUE_CAPS::default(); n as usize];
    if n == 0 || HidP_GetValueCaps(kind, v.as_mut_ptr(), &mut n, data) != HIDP_STATUS_SUCCESS {
        return Vec::new();
    }
    v.truncate(n as usize);
    v
}

fn usage_of(c: &HIDP_VALUE_CAPS) -> (u16, u16) {
    unsafe {
        if c.IsRange {
            (c.Anonymous.Range.UsageMin, c.Anonymous.Range.UsageMax)
        } else {
            (c.Anonymous.NotRange.Usage, c.Anonymous.NotRange.Usage)
        }
    }
}

fn is(c: &HIDP_VALUE_CAPS, page: u16, usage: u16) -> bool {
    let (a, b) = usage_of(c);
    c.UsagePage == page && (a..=b).contains(&usage)
}

fn range_of(c: &HIDP_VALUE_CAPS) -> Range {
    Range {
        logical: (c.LogicalMin, c.LogicalMax),
        physical: (c.PhysicalMin, c.PhysicalMax),
        unit: c.Units,
        unit_exp: c.UnitsExp,
    }
}

/// Ask the touchpad how its click works. Some drivers refuse; that is fine.
unsafe fn click_type(handle: HANDLE, caps: &HIDP_CAPS, data: PHIDP_PREPARSED_DATA) -> Option<u32> {
    let features = value_caps(HidP_Feature, caps.NumberFeatureValueCaps, data);
    let cap = features.iter().find(|c| is(c, hid::PAGE_DIGITIZER, hid::USAGE_BUTTON_TYPE))?;
    let mut len = 0u32;
    GetRawInputDeviceInfoW(handle, RIDI_DEVICENAME, null_mut(), &mut len);
    let mut name = vec![0u16; len as usize + 1];
    if GetRawInputDeviceInfoW(handle, RIDI_DEVICENAME, name.as_mut_ptr() as _, &mut len) == u32::MAX {
        return None;
    }
    let file = CreateFileW(name.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut());
    if file == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut report = vec![0u8; caps.FeatureReportByteLength as usize];
    let mut out = None;
    if !report.is_empty() {
        report[0] = cap.ReportID;
        if HidD_GetFeature(file, report.as_mut_ptr() as _, report.len() as u32) {
            let mut v = 0u32;
            if HidP_GetUsageValue(HidP_Feature, hid::PAGE_DIGITIZER, cap.LinkCollection, hid::USAGE_BUTTON_TYPE,
                &mut v, data, report.as_ptr(), report.len() as u32) == HIDP_STATUS_SUCCESS {
                out = Some(v);
            }
        }
    }
    CloseHandle(file);
    out
}

unsafe fn open(handle: HANDLE) -> Option<Pad> {
    let mut info: RID_DEVICE_INFO = std::mem::zeroed();
    info.cbSize = size_of::<RID_DEVICE_INFO>() as u32;
    let mut size = info.cbSize;
    if GetRawInputDeviceInfoW(handle, RIDI_DEVICEINFO, &mut info as *mut _ as _, &mut size) == u32::MAX {
        return None;
    }
    let h = info.Anonymous.hid;
    if info.dwType != RIM_TYPEHID || h.usUsagePage != hid::PAGE_DIGITIZER || h.usUsage != hid::USAGE_TOUCHPAD {
        return None;
    }
    let mut size = 0u32;
    GetRawInputDeviceInfoW(handle, RIDI_PREPARSEDDATA, null_mut(), &mut size);
    let mut preparsed = vec![0u64; (size as usize).div_ceil(8)];
    if size == 0 || GetRawInputDeviceInfoW(handle, RIDI_PREPARSEDDATA, preparsed.as_mut_ptr() as _, &mut size) == u32::MAX {
        return None;
    }
    let data = preparsed.as_ptr() as PHIDP_PREPARSED_DATA;
    let mut caps: HIDP_CAPS = std::mem::zeroed();
    if HidP_GetCaps(data, &mut caps) != HIDP_STATUS_SUCCESS {
        return None;
    }
    let inputs = value_caps(HidP_Input, caps.NumberInputValueCaps, data);

    let mut slots: BTreeMap<u16, Slot> = BTreeMap::new();
    for c in inputs.iter().filter(|c| is(c, hid::PAGE_DIGITIZER, hid::USAGE_CONTACT_ID)) {
        slots.insert(c.LinkCollection, Slot { link: c.LinkCollection, ..Default::default() });
    }
    let mut mechanical = None;
    for c in &inputs {
        if is(c, hid::PAGE_SENSOR, hid::USAGE_MECHANICAL_FORCE) {
            mechanical = Some((c.LinkCollection, range_of(c)));
        }
        let Some(s) = slots.get_mut(&c.LinkCollection) else { continue };
        if is(c, hid::PAGE_GENERIC, hid::USAGE_X) {
            s.x = range_of(c);
        } else if is(c, hid::PAGE_GENERIC, hid::USAGE_Y) {
            s.y = range_of(c);
        } else if is(c, hid::PAGE_DIGITIZER, hid::USAGE_PRESSURE) {
            s.pressure = Some(range_of(c));
        }
    }
    let slots: Vec<Slot> = slots.into_values().collect();
    let first = *slots.first()?;

    let in_grams = mechanical.is_some_and(|(_, r)| r.grams(0).is_some())
        || first.pressure.is_some_and(|r| r.grams(0).is_some());
    let any = mechanical.is_some() || first.pressure.is_some();
    let force = if in_grams { Force::Yes } else if any { Force::Unitless } else { Force::No };

    let mut facts = vec![format!("Precision touchpad {:04X}:{:04X}", h.dwVendorId, h.dwProductId)];
    facts.push(format!("Tracks up to {} fingers per report, with position", slots.len()));
    facts.push(match force {
        Force::Yes => "Force field: present, in grams".into(),
        Force::Unitless => "Pressure field: present, but with no unit".into(),
        _ => "Pressure field: not in its report. Force field: not in its report".to_string(),
    });
    match click_type(handle, &caps, data) {
        Some(v) => facts.push(format!("Click: {}", hid::button_type(v))),
        None => facts.push("Click: the driver did not say how it works".into()),
    }
    let span = |r: Range| if r.physical.1 > r.physical.0 { (r.physical.1 - r.physical.0) as f32 } else { (r.logical.1 - r.logical.0) as f32 };
    let (w, d) = (span(first.x), span(first.y));
    let aspect = if w > 0.0 && d > 0.0 { (w / d).clamp(1.0, 2.6) } else { 1.6 };
    Some(Pad { handle, preparsed, slots, mechanical, facts, force, aspect })
}

unsafe fn find() -> Option<Pad> {
    let item = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut n = 0u32;
    GetRawInputDeviceList(null_mut(), &mut n, item);
    let mut list: Vec<RAWINPUTDEVICELIST> = vec![std::mem::zeroed(); n as usize + 4];
    n = list.len() as u32;
    let got = GetRawInputDeviceList(list.as_mut_ptr(), &mut n, item);
    if got == u32::MAX {
        return None;
    }
    list[..got as usize].iter().filter(|d| d.dwType == RIM_TYPEHID).find_map(|d| open(d.hDevice))
}

struct Finger {
    x: f32,
    y: f32,
    grams: f32,
    seen: Instant,
}

/// Read one HID report into the set of fingers. Returns whole-pad grams if the pad reports them.
unsafe fn read_report(pad: &Pad, report: &mut [u8], fingers: &mut BTreeMap<u32, Finger>) -> Option<f32> {
    let data = pad.data();
    let len = report.len() as u32;
    let value = |page, link, usage, report: &[u8]| {
        let mut v = 0u32;
        (HidP_GetUsageValue(HidP_Input, page, link, usage, &mut v, data, report.as_ptr(), len) == HIDP_STATUS_SUCCESS).then_some(v)
    };
    // Pads that send one finger per report put the finger total in the first and 0 in the rest,
    // so unused slots are recognised by being empty instead of by the count.
    for s in &pad.slots {
        let Some(id) = value(hid::PAGE_DIGITIZER, s.link, hid::USAGE_CONTACT_ID, report) else { continue };
        let mut usages = [0u16; 32];
        let mut n = usages.len() as u32;
        let ok = HidP_GetUsages(HidP_Input, hid::PAGE_DIGITIZER, s.link, usages.as_mut_ptr(), &mut n, data, report.as_mut_ptr(), len);
        let tip = ok == HIDP_STATUS_SUCCESS && usages[..n as usize].contains(&hid::USAGE_TIP);
        let x = value(hid::PAGE_GENERIC, s.link, hid::USAGE_X, report);
        let y = value(hid::PAGE_GENERIC, s.link, hid::USAGE_Y, report);
        if !tip {
            // An all-zero slot is padding, not finger 0 lifting.
            if (x, y) != (Some(0), Some(0)) {
                fingers.remove(&id);
            }
            continue;
        }
        let (Some(x), Some(y)) = (x, y) else { continue };
        let grams = s.pressure.and_then(|r| {
            value(hid::PAGE_DIGITIZER, s.link, hid::USAGE_PRESSURE, report).and_then(|v| r.grams(signed(v, &r)))
        });
        fingers.insert(id, Finger {
            x: s.x.fraction(signed(x, &s.x)),
            y: s.y.fraction(signed(y, &s.y)),
            grams: grams.unwrap_or(0.0),
            seen: Instant::now(),
        });
    }
    pad.mechanical.and_then(|(link, r)| {
        value(hid::PAGE_SENSOR, link, hid::USAGE_MECHANICAL_FORCE, report).and_then(|v| r.grams(signed(v, &r)))
    })
}

pub fn start(link: Link, wake: Arc<dyn Fn() + Send + Sync>) {
    std::thread::spawn(move || unsafe {
        let log = std::env::var_os("GRAMPAD_LOG").is_some();
        let pad = loop {
            if let Some(p) = find() {
                break p;
            }
            {
                let mut s = link.lock().unwrap();
                s.force = Force::NoPad;
                s.facts = vec!["Windows does not list a Precision Touchpad. Check that the touchpad is on and its driver is installed.".into()];
            }
            wake();
            std::thread::sleep(Duration::from_secs(2));
        };
        {
            let mut s = link.lock().unwrap();
            s.force = pad.force;
            s.facts = pad.facts.clone();
            s.aspect = pad.aspect;
        }
        wake();

        // Raw Input needs a window; this one is never shown.
        let class = wide("STATIC");
        let hwnd = CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
        let reg = RAWINPUTDEVICE {
            usUsagePage: hid::PAGE_DIGITIZER,
            usUsage: hid::USAGE_TOUCHPAD,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        if hwnd.is_null() || RegisterRawInputDevices(&reg, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            link.lock().unwrap().facts.push("Windows refused to share live touches with this app.".into());
            wake();
            return;
        }
        // Wakes the loop when the pad goes quiet, so a missed "lifted" cannot leave a ghost touch.
        SetTimer(hwnd, 1, 250, None);

        let mut fingers: BTreeMap<u32, Finger> = BTreeMap::new();
        let mut msg: MSG = std::mem::zeroed();
        let mut buf: Vec<u64> = Vec::new();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let mut whole = None;
            if msg.message == WM_INPUT {
                let head = size_of::<RAWINPUTHEADER>() as u32;
                let mut size = 0u32;
                GetRawInputData(msg.lParam as HRAWINPUT, RID_INPUT, null_mut(), &mut size, head);
                buf.resize((size as usize).div_ceil(8).max(8), 0);
                let got = GetRawInputData(msg.lParam as HRAWINPUT, RID_INPUT, buf.as_mut_ptr() as _, &mut size, head);
                if got != u32::MAX && got > 0 {
                    let raw = &*(buf.as_ptr() as *const RAWINPUT);
                    if raw.header.dwType == RIM_TYPEHID && raw.header.hDevice == pad.handle {
                        let (each, count) = (raw.data.hid.dwSizeHid as usize, raw.data.hid.dwCount as usize);
                        let base = std::ptr::addr_of!(raw.data.hid.bRawData) as *mut u8;
                        let offset = base as usize - buf.as_ptr() as usize;
                        if each > 0 && offset + each * count <= got as usize {
                            for i in 0..count {
                                let report = std::slice::from_raw_parts_mut(base.add(i * each), each);
                                whole = read_report(&pad, report, &mut fingers).or(whole);
                            }
                        }
                    }
                }
            }
            DispatchMessageW(&msg);
            let before = fingers.len();
            fingers.retain(|_, f| f.seen.elapsed() < Duration::from_millis(1500));
            if msg.message != WM_INPUT && before == fingers.len() {
                continue;
            }
            let grams = whole.unwrap_or_else(|| fingers.values().map(|f| f.grams).sum()).max(0.0);
            if log {
                println!("touch  contacts={} grams={grams:.1}", fingers.len());
            }
            {
                let mut s = link.lock().unwrap();
                s.contacts = fingers.iter().map(|(id, f)| Contact { id: *id as i32, x: f.x, y: f.y, grams: f.grams }).collect();
                let n = fingers.len() as f32;
                s.centre = (n > 0.0).then(|| {
                    (fingers.values().map(|f| f.x).sum::<f32>() / n, fingers.values().map(|f| f.y).sum::<f32>() / n)
                });
                s.grams = grams;
                s.last_frame = Some(Instant::now());
                s.frames += 1;
            }
            wake();
        }
    });
}
