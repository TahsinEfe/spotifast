//! The program behind the widget: Windows starts it when the Widgets Board
//! wants the widget, and it asks Spotifast for the song while the board shows.

use crate::bindings::*;
use crate::card::{self, Device, Kind, Playing, Size};
use crate::channel;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use std::{ffi::c_void, fs::OpenOptions, io::Write, ptr::null_mut};
use windows_core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, Ref, Result, implement};

const PROVIDER: GUID = GUID::from_u128(0x1D0C2B7E_5A43_4C1B_9F0E_6B8E3D52A7C4);

/// How often to ask for the song while a widget shows, and just after a
/// press, when it is about to change.
const ASK: Duration = Duration::from_secs(1);
const ASK_AFTER_PRESS: Duration = Duration::from_millis(150);
const PRESS_SETTLES: Duration = Duration::from_secs(2);
/// Asking for the devices makes Spotifast ask Spotify, and answers with what
/// it knew before. So the second time comes soon and the others seldom.
const ASK_DEVICES_AGAIN: Duration = Duration::from_secs(2);
const ASK_DEVICES: Duration = Duration::from_secs(15);

/// The widgets on show, by Windows's id for them.
struct Shown {
    widgets: HashMap<String, Widget>,
    pressed: Option<Instant>,
    /// Something changed since the song was last asked for.
    changed: bool,
}

impl Shown {
    fn pressing(&self) -> bool {
        self.pressed.is_some_and(|at| at.elapsed() < PRESS_SETTLES)
    }
}

struct Widget {
    kind: Kind,
    size: Size,
    /// What it shows now; none when it must be drawn whatever is playing.
    drawn: Option<(Playing, Vec<Device>)>,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
static CHANGED: Condvar = Condvar::new();

fn shown() -> MutexGuard<'static, Option<Shown>> {
    SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn change(edit: impl FnOnce(&mut Shown)) {
    let mut guard = shown();
    let shown = guard.get_or_insert_with(|| Shown {
        widgets: HashMap::new(),
        pressed: None,
        changed: true,
    });
    edit(shown);
    shown.changed = true;
    drop(guard);
    CHANGED.notify_all();
}

fn log(line: impl std::fmt::Display) {
    let path = std::env::temp_dir().join("spotifast-widget-test.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

fn spotifast_folder(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("paolino")
        .join("spotifast")
        .join(name)
}

fn ask() -> Playing {
    match channel::send(&spotifast_folder("data"), "nowplaying") {
        Ok(reply) => Playing::from_reply(&reply),
        Err(_) => Playing::NotRunning,
    }
}

/// The colour of the cover, kept until the cover changes. Spotifast may still
/// be downloading it, so a missing one is looked for again.
fn accent(playing: &Playing, known: &mut Option<(String, Option<[u8; 3]>)>) -> Option<[u8; 3]> {
    let Playing::Song(song) = playing else {
        return None;
    };
    if let Some((url, accent)) = known
        && *url == song.art_url
    {
        return *accent;
    }
    let cover = card::cached_cover(&spotifast_folder("cache"), &song.art_url);
    let accent = card::accent(&std::fs::read(cover).ok()?);
    *known = Some((song.art_url.clone(), accent));
    accent
}

/// The devices as last heard, asked for only while a widget lists them.
#[derive(Default)]
struct Devices {
    list: Vec<Device>,
    asked: Option<Instant>,
    /// The answer before this one was already recent.
    settled: bool,
}

impl Devices {
    fn follow(&mut self, listed: bool, pressed: bool) {
        if !listed {
            *self = Self::default();
            return;
        }
        let wait = if self.settled && !pressed {
            ASK_DEVICES
        } else {
            ASK_DEVICES_AGAIN
        };
        if self.asked.is_some_and(|at| at.elapsed() < wait) {
            return;
        }
        self.settled = self.asked.is_some();
        self.asked = Some(Instant::now());
        if let Ok(reply) = channel::send(&spotifast_folder("data"), "devices") {
            self.list = card::devices_from_reply(&reply);
        }
    }
}

fn draw(
    id: &str,
    kind: Kind,
    playing: &Playing,
    devices: &[Device],
    size: Size,
    accent: Option<[u8; 3]>,
) -> Result<()> {
    let update = WidgetUpdateRequestOptions::CreateInstance(id)?;
    update.SetTemplate(&card::template(kind, playing, devices, size).to_string())?;
    update.SetData(&card::data(playing, devices, accent).to_string())?;
    WidgetManager::GetDefault()?.UpdateWidget(&update)
}

/// Keeps the shown widgets up to date, and sleeps while there are none.
fn follow() {
    let mut known = None;
    let mut coloured = false;
    let mut devices = Devices::default();
    loop {
        {
            let guard = shown();
            let mut guard = CHANGED
                .wait_while(guard, |shown| {
                    shown.as_ref().is_none_or(|shown| shown.widgets.is_empty())
                })
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(shown) = guard.as_mut() {
                shown.changed = false;
            }
        }
        let playing = ask();
        let (listed, pressed) = shown().as_ref().map_or((false, false), |shown| {
            let listed = |widget: &Widget| widget.kind == Kind::Devices;
            (shown.widgets.values().any(listed), shown.pressing())
        });
        devices.follow(listed, pressed);
        let accent = accent(&playing, &mut known);
        // The cover arrived after the song was drawn without its colour.
        let recolour = accent.is_some() && !coloured;
        coloured = accent.is_some();
        let content = (playing.clone(), devices.list.clone());
        let stale: Vec<(String, Kind, Size)> = shown()
            .iter()
            .flat_map(|shown| &shown.widgets)
            .filter(|(_, widget)| recolour || widget.drawn.as_ref() != Some(&content))
            .map(|(id, widget)| (id.clone(), widget.kind, widget.size))
            .collect();
        for (id, kind, size) in stale {
            match draw(&id, kind, &playing, &devices.list, size, accent) {
                Ok(()) => {
                    if let Some(widget) = shown().as_mut().and_then(|s| s.widgets.get_mut(&id))
                        && widget.size == size
                    {
                        widget.drawn = Some(content.clone());
                    }
                }
                Err(error) => log(format_args!("draw: {error:?}")),
            }
        }
        let guard = shown();
        let pressed = guard.as_ref().is_some_and(Shown::pressing);
        let wait = if pressed { ASK_AFTER_PRESS } else { ASK };
        drop(CHANGED.wait_timeout_while(guard, wait, |shown| {
            shown.as_ref().is_none_or(|shown| !shown.changed)
        }));
    }
}

fn show(context: &WidgetContext) -> Result<()> {
    let id = context.Id()?;
    let kind = Kind::from_id(&context.DefinitionId()?);
    let size = match context.Size()? {
        WidgetSize::Small => Size::Small,
        WidgetSize::Large => Size::Large,
        _ => Size::Medium,
    };
    change(|shown| {
        shown.widgets.insert(
            id,
            Widget {
                kind,
                size,
                drawn: None,
            },
        );
    });
    Ok(())
}

fn hide(id: &HSTRING) {
    let id = id.to_string_lossy();
    change(|shown| {
        shown.widgets.remove(&id);
    });
}

#[implement(IWidgetProvider)]
struct Provider;

impl IWidgetProvider_Impl for Provider_Impl {
    fn CreateWidget(&self, context: Ref<WidgetContext>) -> Result<()> {
        show(context.ok()?)
    }
    fn DeleteWidget(&self, id: &HSTRING, _state: &HSTRING) -> Result<()> {
        hide(id);
        Ok(())
    }
    fn OnActionInvoked(&self, args: Ref<WidgetActionInvokedArgs>) -> Result<()> {
        let args = args.ok()?;
        if let Some(request) = card::request(&args.Verb()?, &args.Data()?) {
            if let Err(error) = channel::send(&spotifast_folder("data"), &request) {
                log(format_args!("{request}: {error}"));
            }
            change(|shown| shown.pressed = Some(Instant::now()));
        }
        Ok(())
    }
    fn OnWidgetContextChanged(&self, args: Ref<WidgetContextChangedArgs>) -> Result<()> {
        show(&args.ok()?.WidgetContext()?)
    }
    fn Activate(&self, context: Ref<WidgetContext>) -> Result<()> {
        show(context.ok()?)
    }
    fn Deactivate(&self, id: &HSTRING) -> Result<()> {
        hide(id);
        Ok(())
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if object.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *object = null_mut() };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let provider: IWidgetProvider = Provider.into();
        unsafe { provider.query(iid, object) }.ok()
    }
    fn LockServer(&self, _lock: BOOL) -> HRESULT {
        HRESULT(0)
    }
}

fn serve() -> Result<()> {
    unsafe {
        CoInitializeEx(null_mut(), COINIT_MULTITHREADED as u32).ok()?;
        let factory: IClassFactory = Factory.into();
        let mut cookie = 0;
        CoRegisterClassObject(
            &PROVIDER,
            factory.as_raw(),
            CLSCTX_LOCAL_SERVER as u32,
            REGCLS_MULTIPLEUSE as u32,
            &mut cookie,
        )
        .ok()?;
        log("preview started");
        follow();
    }
    Ok(())
}

pub fn run() {
    std::panic::set_hook(Box::new(|panic| log(panic)));
    if let Err(error) = serve() {
        log(format_args!("serve: {error:?}"));
    }
}
