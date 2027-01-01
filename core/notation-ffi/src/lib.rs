//! C ABI over notation-core. The matching header is `include/notation_core.h`;
//! keep both in sync.
//!
//! Conventions: all functions must be called from one thread at a time per
//! notebook. Strings in are NUL-terminated UTF-8. Strings out are owned by the
//! caller and released with `nt_string_free`; meshes with `nt_mesh_free`.
//! Functions that can fail return NULL / false / -1 and set a message readable
//! with `nt_last_error` (valid until the next failing call on the same thread).

#![allow(clippy::missing_safety_doc)]

use notation_core::cover::{self, Cover, CoverImage};
use notation_core::geometry::Affine;
use notation_core::ink::StrokeBuilder;
use notation_core::library;
use notation_core::vault;
use zeroize::Zeroize;
use notation_core::mesh::{self, Mesh, Vertex};
use notation_core::table::{AxisKind, CellStyle};
use notation_core::formula::FUNCTIONS;
use notation_core::{bridge, recognized, Locale, TextBox, Paper, Color, Dash, Eraser, Notebook, PageTemplate, RawSample, StrokeStyle, Tool};
use std::cell::RefCell;
use std::ffi::{c_char, CStr, CString};
use std::path::Path;
use std::ptr;

pub struct NtNotebook {
    nb: Notebook,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NtSample {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub altitude: f32,
    pub azimuth: f32,
    pub timestamp: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NtStyle {
    /// NT_TOOL_*: 0 pen, 1 highlighter, 2 ballpoint, 3 fountain, 4 brush, 5 pencil.
    pub tool: u32,
    /// 0xRRGGBBAA.
    pub color: u32,
    pub width: f32,
    /// 0 solid, 1 dashed, 2 dotted.
    pub dash: u32,
    /// Bit 0: width follows pressure (highlighter).
    pub flags: u32,
}

#[repr(C)]
pub struct NtMesh {
    pub vertices: *const Vertex,
    pub vertex_count: usize,
    pub indices: *const u32,
    pub index_count: usize,
}

#[repr(C)]
struct MeshBox {
    header: NtMesh,
    mesh: Mesh,
}

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::default());
}

fn set_error(msg: impl ToString) {
    let s = CString::new(msg.to_string().replace('\0', " ")).unwrap_or_default();
    LAST_ERROR.with(|e| *e.borrow_mut() = s);
}

unsafe fn str_arg<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    CStr::from_ptr(p).to_str().ok()
}

fn out_string(s: String) -> *mut c_char {
    CString::new(s.replace('\0', " ")).map(CString::into_raw).unwrap_or(ptr::null_mut())
}

fn out_mesh(mesh: Mesh) -> *mut NtMesh {
    let mut b = Box::new(MeshBox {
        header: NtMesh { vertices: ptr::null(), vertex_count: 0, indices: ptr::null(), index_count: 0 },
        mesh,
    });
    b.header = NtMesh {
        vertices: b.mesh.vertices.as_ptr(),
        vertex_count: b.mesh.vertices.len(),
        indices: b.mesh.indices.as_ptr(),
        index_count: b.mesh.indices.len(),
    };
    Box::into_raw(b) as *mut NtMesh
}

#[repr(C)]
pub struct NtInkLine {
    pub key: u64,
    pub height: f32,
    pub stroke_count: u32,
}

#[repr(C)]
pub struct NtInkLines {
    pub lines: *const NtInkLine,
    pub line_count: usize,
    pub point_counts: *const u32,
    pub xy: *const f32,
}

#[repr(C)]
struct InkLinesBox {
    header: NtInkLines,
    lines: Vec<NtInkLine>,
    point_counts: Vec<u32>,
    xy: Vec<f32>,
}

/// The handwriting of a page as shown, split in lines.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_ink_lines(nb: *const NtNotebook, page: *const c_char) -> *mut NtInkLines {
    if nb.is_null() { return ptr::null_mut(); }
    let mut b = Box::new(InkLinesBox {
        header: NtInkLines { lines: ptr::null(), line_count: 0, point_counts: ptr::null(), xy: ptr::null() },
        lines: Vec::new(),
        point_counts: Vec::new(),
        xy: Vec::new(),
    });
    for (line, strokes) in str_arg(page).map(|p| (*nb).nb.writing(p)).unwrap_or_default() {
        b.lines.push(NtInkLine { key: line.key, height: line.height, stroke_count: strokes.len() as u32 });
        for s in strokes {
            b.point_counts.push(s.points.len() as u32);
            b.xy.extend(s.points.iter().flat_map(|p| [p.x, p.y]));
        }
    }
    b.header = NtInkLines { lines: b.lines.as_ptr(), line_count: b.lines.len(), point_counts: b.point_counts.as_ptr(), xy: b.xy.as_ptr() };
    Box::into_raw(b) as *mut NtInkLines
}

#[no_mangle]
pub unsafe extern "C" fn nt_ink_lines_free(l: *mut NtInkLines) {
    if !l.is_null() {
        drop(Box::from_raw(l as *mut InkLinesBox));
    }
}

fn style(s: NtStyle) -> StrokeStyle {
    StrokeStyle {
        tool: Tool::from_index(s.tool),
        color: Color(s.color),
        width: s.width.clamp(0.1, 200.0),
        dash: Dash::from_index(s.dash),
        pressure: s.flags & 1 != 0,
        nib_turned: false,
    }
}

unsafe fn samples(p: *const NtSample, n: usize) -> Vec<RawSample> {
    if p.is_null() || n == 0 {
        return Vec::new();
    }
    std::slice::from_raw_parts(p, n)
        .iter()
        .map(|s| RawSample {
            x: s.x,
            y: s.y,
            pressure: s.pressure,
            altitude: s.altitude,
            azimuth: s.azimuth,
            timestamp: s.timestamp,
        })
        .collect()
}

#[no_mangle]
pub extern "C" fn nt_last_error() -> *const c_char {
    LAST_ERROR.with(|e| e.borrow().as_ptr())
}

#[no_mangle]
pub unsafe extern "C" fn nt_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

#[no_mangle]
pub unsafe extern "C" fn nt_mesh_free(m: *mut NtMesh) {
    if !m.is_null() {
        drop(Box::from_raw(m as *mut MeshBox));
    }
}

#[no_mangle]
pub extern "C" fn nt_page_width() -> f32 {
    notation_core::PAGE_WIDTH
}

#[no_mangle]
pub extern "C" fn nt_page_height() -> f32 {
    notation_core::PAGE_HEIGHT
}

#[no_mangle]
pub extern "C" fn nt_package_extension() -> *const c_char {
    c"notation".as_ptr()
}

// MARK: - Notebook lifecycle

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_create(
    path: *const c_char,
    device: *const c_char,
    id: *const c_char,
    title: *const c_char,
    template: u32,
) -> *mut NtNotebook {
    let (Some(path), Some(device), Some(id), Some(title)) = (str_arg(path), str_arg(device), str_arg(id), str_arg(title))
    else {
        set_error("invalid argument");
        return ptr::null_mut();
    };
    match Notebook::create(Path::new(path), device, id, title, PageTemplate::from_index(template)) {
        Ok(nb) => Box::into_raw(Box::new(NtNotebook { nb })),
        Err(e) => {
            set_error(e);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_open(path: *const c_char, device: *const c_char) -> *mut NtNotebook {
    let (Some(path), Some(device)) = (str_arg(path), str_arg(device)) else {
        set_error("invalid argument");
        return ptr::null_mut();
    };
    match Notebook::open(Path::new(path), device) {
        Ok(nb) => Box::into_raw(Box::new(NtNotebook { nb })),
        Err(e) => {
            set_error(e);
            ptr::null_mut()
        }
    }
}

/// The same for the list: a secure notebook that is locked is opened too, but only its
/// title, folder, cover, favorite and deletion are known, and can be changed.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_open_listed(path: *const c_char, device: *const c_char) -> *mut NtNotebook {
    let (Some(path), Some(device)) = (str_arg(path), str_arg(device)) else {
        set_error("invalid argument");
        return ptr::null_mut();
    };
    match Notebook::open_listed(Path::new(path), device) {
        Ok(nb) => Box::into_raw(Box::new(NtNotebook { nb })),
        Err(e) => {
            set_error(e);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_is_locked(nb: *const NtNotebook) -> bool {
    if nb.is_null() { return true; }
    (*nb).nb.is_locked()
}

/// Whether the list shows something else while this secure notebook is locked.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_is_listing_old(nb: *const NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.is_listing_old()
}

/// Corrects that, to be flushed. True if there was something to correct.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_update_listing(nb: *mut NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.update_listing()
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_free(nb: *mut NtNotebook) {
    if !nb.is_null() {
        drop(Box::from_raw(nb));
    }
}

/// Summary of a notebook package for lists (JSON, same shape as `nt_notebook_info_json`).
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_summary_json(path: *const c_char) -> *mut c_char {
    let Some(path) = str_arg(path) else {
        set_error("invalid argument");
        return ptr::null_mut();
    };
    match Notebook::open(Path::new(path), "reader") {
        Ok(nb) => out_string(serde_json::to_string(&nb.info()).unwrap_or_default()),
        Err(e) => {
            set_error(e);
            ptr::null_mut()
        }
    }
}

/// Re-reads the other devices' logs. 1 = changed, 0 = unchanged, -1 = error.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_reload(nb: *mut NtNotebook) -> i32 {
    if nb.is_null() { return -1; }
    match (*nb).nb.reload() {
        Ok(true) => 1,
        Ok(false) => 0,
        Err(e) => {
            set_error(e);
            -1
        }
    }
}

/// Save on forced lock, or recover on the next interactive open.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_secure_recovery(nb: *mut NtNotebook, root: *const c_char, saving: bool) -> bool {
    if nb.is_null() { return false; }
    let Some(root) = str_arg(root) else { return false };
    (*nb).nb.secure_recovery(Path::new(root), saving).map_err(set_error).is_ok()
}

/// Appends pending local operations to this device's log. 0 = ok, -1 = error.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_flush(nb: *mut NtNotebook) -> i32 {
    if nb.is_null() { return -1; }
    match (*nb).nb.flush() {
        Ok(()) => 0,
        Err(e) => {
            set_error(e);
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_has_pending(nb: *const NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.has_pending()
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_revision(nb: *const NtNotebook) -> u64 {
    if nb.is_null() { return 0; }
    (*nb).nb.revision()
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_info_json(nb: *const NtNotebook) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    out_string(serde_json::to_string(&(*nb).nb.info()).unwrap_or_default())
}

// MARK: - Edits

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_set_title(nb: *mut NtNotebook, title: *const c_char) {
    if nb.is_null() { return; }
    if let Some(t) = str_arg(title) {
        (*nb).nb.set_title(t);
    }
}

/// Folder the notebook is listed in ("" = none).
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_set_folder(nb: *mut NtNotebook, folder: *const c_char) {
    if nb.is_null() { return; }
    if let Some(f) = str_arg(folder) {
        (*nb).nb.set_folder(f);
    }
}

/// When the notebook was deleted, in milliseconds since 1970 (0 = it is not).
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_set_deleted(nb: *mut NtNotebook, deleted: u64) {
    if nb.is_null() { return; }
    (*nb).nb.set_deleted(deleted);
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_set_favorite(nb: *mut NtNotebook, favorite: bool) {
    if nb.is_null() { return; }
    (*nb).nb.set_favorite(favorite);
}

/// Cover as JSON, see `nt_cover_render`. False if it does not parse.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_set_cover(nb: *mut NtNotebook, cover: *const c_char) -> bool {
    if nb.is_null() { return false; }
    parse_cover(cover).map(|c| (*nb).nb.set_cover(c)).is_some()
}

// MARK: - Library

/// Folders in the library beside the notebooks of directory `root`, as a JSON list.
#[no_mangle]
pub unsafe extern "C" fn nt_library_folders_json(root: *const c_char) -> *mut c_char {
    let Some(root) = str_arg(root) else { return ptr::null_mut() };
    match library::folders(Path::new(root)) {
        Ok(f) => out_string(serde_json::to_string(&f).unwrap_or_default()),
        Err(e) => {
            set_error(e);
            ptr::null_mut()
        }
    }
}

/// Appends changes (a JSON list) to the library log of `device`.
#[no_mangle]
pub unsafe extern "C" fn nt_library_change(root: *const c_char, device: *const c_char, changes: *const c_char) -> bool {
    let (Some(root), Some(device), Some(changes)) = (str_arg(root), str_arg(device), str_arg(changes)) else { return false };
    let result = serde_json::from_str(changes).map_err(std::io::Error::from).and_then(|c| library::change(Path::new(root), device, c));
    if let Err(e) = &result {
        set_error(e);
    }
    result.is_ok()
}

/// Adds the notebook package `from` to `into`, made if needed.
#[no_mangle]
pub unsafe extern "C" fn nt_package_merge(from: *const c_char, into: *const c_char) -> bool {
    let (Some(from), Some(into)) = (str_arg(from), str_arg(into)) else { return false };
    let result = notation_core::transfer::merge_package(Path::new(from), Path::new(into));
    if let Err(e) = &result {
        set_error(e);
    }
    result.is_ok()
}

// MARK: - Recognized text

/// Adds what was read in a notebook (`recognized::Recognized`, a JSON list) for other
/// devices. How much was new, -1 on error; with `only_look` nothing is written.
#[no_mangle]
pub unsafe extern "C" fn nt_recognized_add(package: *const c_char, device: *const c_char, found: *const c_char, only_look: bool) -> i32 {
    let (Some(package), Some(device), Some(found)) = (str_arg(package), str_arg(device), str_arg(found)) else { return -1 };
    let result = serde_json::from_str(found).map_err(std::io::Error::from).and_then(|f| recognized::add(Path::new(package), device, f, only_look));
    result.map_err(set_error).map_or(-1, |n| n as i32)
}

// MARK: - Two folders kept the same

/// What to do so that the notebooks of `copy` are those of `main`, as JSON.
#[no_mangle]
pub unsafe extern "C" fn nt_bridge_plan_json(main: *const c_char, copy: *const c_char, state: *const c_char) -> *mut c_char {
    let (Some(main), Some(copy), Some(state)) = (str_arg(main), str_arg(copy), str_arg(state)) else { return ptr::null_mut() };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    out_result(bridge::plan(Path::new(main), Path::new(copy), Path::new(state), now).and_then(|p| Ok(serde_json::to_string(&p)?)))
}

/// 1 if there is something to bring back, 0 if not, -1 on error.
#[no_mangle]
pub unsafe extern "C" fn nt_bridge_bring(main: *const c_char, copy: *const c_char, name: *const c_char) -> i32 {
    let (Some(main), Some(copy), Some(name)) = (str_arg(main), str_arg(copy), str_arg(name)) else { return -1 };
    bridge::bring(Path::new(main), Path::new(copy), name).map_err(set_error).map_or(-1, i32::from)
}

/// `changed`: one of those to join in the plan.
#[no_mangle]
pub unsafe extern "C" fn nt_bridge_joined(main: *const c_char, copy: *const c_char, state: *const c_char, changed: *const c_char) -> bool {
    let (Some(main), Some(copy), Some(state), Some(changed)) = (str_arg(main), str_arg(copy), str_arg(state), str_arg(changed)) else { return false };
    let changed = serde_json::from_str(changed).map_err(std::io::Error::from);
    is_done(changed.and_then(|c| bridge::joined(Path::new(main), Path::new(copy), Path::new(state), &c)))
}

/// 1 if there were folders to add (with `only_look` they are not), 0 if not, -1 on error.
#[no_mangle]
pub unsafe extern "C" fn nt_bridge_library(from: *const c_char, into: *const c_char, only_look: bool) -> i32 {
    let (Some(from), Some(into)) = (str_arg(from), str_arg(into)) else { return -1 };
    bridge::bring_library(Path::new(from), Path::new(into), only_look).map_err(set_error).map_or(-1, i32::from)
}

// MARK: - Secure notebooks

fn out_result(result: std::io::Result<String>) -> *mut c_char {
    result.map(out_string).unwrap_or_else(|e| {
        set_error(e);
        ptr::null_mut()
    })
}

fn is_done<T>(result: std::io::Result<T>) -> bool {
    result.map_err(set_error).is_ok()
}

/// Makes a vault, unlocked; returns its id.
#[no_mangle]
pub unsafe extern "C" fn nt_vault_create(password: *const c_char) -> *mut c_char {
    out_result(vault::create(str_arg(password).unwrap_or_default()))
}

/// Unlocks the vault of a secure notebook; returns its id.
#[no_mangle]
pub unsafe extern "C" fn nt_vault_unlock(package: *const c_char, password: *const c_char) -> *mut c_char {
    let (Some(package), Some(password)) = (str_arg(package), str_arg(password)) else { return ptr::null_mut() };
    out_result(vault::unlock(Path::new(package), password))
}

/// What `nt_vault_restore` takes to unlock it again: for the system's keychain only.
#[no_mangle]
pub unsafe extern "C" fn nt_vault_secret(id: *const c_char) -> *mut c_char {
    out_result(vault::secret(str_arg(id).unwrap_or_default()))
}

#[no_mangle]
pub unsafe extern "C" fn nt_vault_restore(secret: *const c_char) -> *mut c_char {
    out_result(vault::restore(str_arg(secret).unwrap_or_default()))
}

/// The lock of an unlocked vault, that says nothing without the password.
#[no_mangle]
pub unsafe extern "C" fn nt_vault_lock_json(id: *const c_char) -> *mut c_char {
    out_result(vault::lock_of(str_arg(id).unwrap_or_default()))
}

#[no_mangle]
pub unsafe extern "C" fn nt_vault_unlock_json(lock: *const c_char, password: *const c_char) -> *mut c_char {
    out_result(vault::unlock_with(str_arg(lock).unwrap_or_default(), str_arg(password).unwrap_or_default()))
}

/// Ids of the unlocked vaults (JSON).
#[no_mangle]
pub extern "C" fn nt_vaults_unlocked_json() -> *mut c_char {
    out_string(serde_json::to_string(&vault::unlocked_vaults()).unwrap_or_default())
}

#[no_mangle]
pub extern "C" fn nt_vaults_lock() {
    vault::lock_all();
}

/// 1: it is the password of that vault, 0: it is not, -1: error.
#[no_mangle]
pub unsafe extern "C" fn nt_vault_is_password(id: *const c_char, password: *const c_char) -> i32 {
    match vault::is_password(str_arg(id).unwrap_or_default(), str_arg(password).unwrap_or_default()) {
        Ok(is) => is as i32,
        Err(e) => {
            set_error(e);
            -1
        }
    }
}

/// Then `nt_package_update_lock` on each notebook.
#[no_mangle]
pub unsafe extern "C" fn nt_vault_change_password(id: *const c_char, password: *const c_char) -> bool {
    is_done(vault::change_password(str_arg(id).unwrap_or_default(), str_arg(password).unwrap_or_default()))
}

/// Whether notebooks can be made secure with this lock (`nt_vault_lock_json`) while its vault is locked.
#[no_mangle]
pub unsafe extern "C" fn nt_vault_can_protect(lock: *const c_char) -> bool {
    vault::can_protect(str_arg(lock).unwrap_or_default())
}

/// `{"id":…,"vault":…,"revision":…}`, readable while locked; `vault` is null if it is not a
/// secure notebook, `revision` tells which has the latest password of a vault.
#[no_mangle]
pub unsafe extern "C" fn nt_package_json(package: *const c_char) -> *mut c_char {
    let package = Path::new(str_arg(package).unwrap_or_default());
    out_result(notation_core::store::read_manifest(package).and_then(|m| {
        let vault = vault::vault_of(package)?;
        let revision = if vault.is_some() { vault::lock_revision(package)? } else { 0 };
        Ok(serde_json::json!({ "id": m.id, "vault": vault, "revision": revision }).to_string())
    }))
}

/// Whether its vault, unlocked, has a newer password.
#[no_mangle]
pub unsafe extern "C" fn nt_package_is_lock_old(package: *const c_char) -> bool {
    vault::is_lock_old(Path::new(str_arg(package).unwrap_or_default()))
}

#[no_mangle]
pub unsafe extern "C" fn nt_package_update_lock(package: *const c_char) -> bool {
    is_done(vault::update_lock(Path::new(str_arg(package).unwrap_or_default())))
}

/// Makes at `into` a copy with another id: secure in that vault, or not secure if
/// `id_of_vault` is NULL. `from` is not changed.
#[no_mangle]
pub unsafe extern "C" fn nt_package_convert(from: *const c_char, into: *const c_char, id: *const c_char, id_of_vault: *const c_char) -> bool {
    let (Some(from), Some(into), Some(id)) = (str_arg(from), str_arg(into), str_arg(id)) else { return false };
    is_done(match str_arg(id_of_vault) {
        Some(v) => vault::protect(Path::new(from), Path::new(into), id, v),
        None => vault::unprotect(Path::new(from), Path::new(into), id),
    })
}

/// Makes a secure copy with the lock kept of a vault (`nt_vault_lock_json`), that can be locked.
#[no_mangle]
pub unsafe extern "C" fn nt_package_protect_locked(from: *const c_char, into: *const c_char, id: *const c_char, lock: *const c_char) -> bool {
    let (Some(from), Some(into), Some(id), Some(lock)) = (str_arg(from), str_arg(into), str_arg(id), str_arg(lock)) else { return false };
    is_done(vault::protect_locked(Path::new(from), Path::new(into), id, lock))
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_create_secure(
    vault: *const c_char,
    path: *const c_char,
    device: *const c_char,
    id: *const c_char,
    title: *const c_char,
    template: u32,
) -> *mut NtNotebook {
    let (Some(vault), Some(path), Some(device), Some(id), Some(title)) = (str_arg(vault), str_arg(path), str_arg(device), str_arg(id), str_arg(title))
    else {
        set_error("invalid argument");
        return ptr::null_mut();
    };
    match Notebook::create_secure(vault, Path::new(path), device, id, title, PageTemplate::from_index(template)) {
        Ok(nb) => Box::into_raw(Box::new(NtNotebook { nb })),
        Err(e) => {
            set_error(e);
            ptr::null_mut()
        }
    }
}

#[repr(C)]
pub struct NtBytes {
    pub data: *const u8,
    pub count: usize,
}

#[repr(C)]
struct BytesBox {
    header: NtBytes,
    bytes: Vec<u8>,
}

/// A document of a notebook in clear.
#[no_mangle]
pub unsafe extern "C" fn nt_asset_read(package: *const c_char, path: *const c_char) -> *mut NtBytes {
    let (Some(package), Some(path)) = (str_arg(package), str_arg(path)) else { return ptr::null_mut() };
    match vault::read_asset(Path::new(package), path) {
        Ok(bytes) => {
            let header = NtBytes { data: bytes.as_ptr(), count: bytes.len() };
            Box::into_raw(Box::new(BytesBox { header, bytes })) as *mut NtBytes
        }
        Err(e) => {
            set_error(e);
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn nt_bytes_free(bytes: *mut NtBytes) {
    if !bytes.is_null() {
        let mut b = Box::from_raw(bytes as *mut BytesBox);
        b.bytes.zeroize();
    }
}

/// Copies a file into a notebook, encrypted if it is a secure one.
#[no_mangle]
pub unsafe extern "C" fn nt_asset_add(package: *const c_char, path: *const c_char, source: *const c_char) -> bool {
    let (Some(package), Some(path), Some(source)) = (str_arg(package), str_arg(path), str_arg(source)) else { return false };
    is_done(vault::add_asset(Path::new(package), path, Path::new(source)))
}

// MARK: - Covers

#[repr(C)]
pub struct NtCoverImage {
    pub width: usize,
    pub height: usize,
    /// Opaque RGBA, rows from the top, no padding.
    pub pixels: *const u8,
    pub title: NtTitleArea,
}

/// Where the shell writes the title, as fractions of the cover (zero size: nowhere).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NtTitleArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub vertical: bool,
    pub centered: bool,
    /// 0xRRGGBBAA.
    pub color: u32,
}

#[repr(C)]
struct CoverBox {
    header: NtCoverImage,
    pixels: Vec<u8>,
}

unsafe fn parse_cover(json: *const c_char) -> Option<Cover> {
    match serde_json::from_str(str_arg(json)?) {
        Ok(c) => Some(c),
        Err(e) => {
            set_error(e);
            None
        }
    }
}

fn out_cover(image: Option<CoverImage>) -> *mut NtCoverImage {
    let Some(CoverImage { width, height, pixels, title: t }) = image else {
        set_error("unknown cover");
        return ptr::null_mut();
    };
    let (w, h) = (cover::COVER_WIDTH as f32, cover::COVER_HEIGHT as f32);
    let title = NtTitleArea {
        x: t.x / w, y: t.y / h, width: t.width / w, height: t.height / h,
        vertical: t.vertical, centered: t.centered, color: t.color,
    };
    let mut b = Box::new(CoverBox { header: NtCoverImage { width, height, pixels: ptr::null(), title }, pixels });
    b.header.pixels = b.pixels.as_ptr();
    Box::into_raw(b) as *mut NtCoverImage
}

/// The designs and their colors, as JSON.
#[no_mangle]
pub extern "C" fn nt_cover_catalog_json() -> *mut c_char {
    out_string(serde_json::to_string(&cover::catalog()).unwrap_or_default())
}

/// Room for the title of a cover, as fractions of its size.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NtTitleRoom {
    pub usual_width: f32,
    pub usual_height: f32,
    pub max_width: f32,
    pub max_height: f32,
    pub vertical: bool,
}

/// Size of a laid out title, as fractions of the cover; zero: not known.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NtTitleSize {
    pub width: f32,
    pub height: f32,
}

impl NtTitleSize {
    fn units(self) -> Option<(f32, f32)> {
        let known = self.width.is_finite() && self.height.is_finite() && self.width > 0.0 && self.height > 0.0;
        known.then(|| (self.width * cover::COVER_WIDTH as f32, self.height * cover::COVER_HEIGHT as f32))
    }
}

/// How large the title may be (thread safe). False: no title, or an unknown design.
#[no_mangle]
pub unsafe extern "C" fn nt_cover_title_room(cover: *const c_char, out: *mut NtTitleRoom) -> bool {
    if out.is_null() { return false; }
    let Some(r) = parse_cover(cover).and_then(|c| cover::title_room(&c)) else { return false };
    let (w, h) = (cover::COVER_WIDTH as f32, cover::COVER_HEIGHT as f32);
    *out = NtTitleRoom {
        usual_width: r.usual.0 / w, usual_height: r.usual.1 / h,
        max_width: r.max.0 / w, max_height: r.max.1 / h, vertical: r.vertical,
    };
    true
}

/// Draws a cover (thread safe); `notebook`: id that varies the paper, NULL for the sample.
/// The label adapts to `title`.
#[no_mangle]
pub unsafe extern "C" fn nt_cover_render(cover: *const c_char, notebook: *const c_char, width: usize, title: NtTitleSize) -> *mut NtCoverImage {
    let Some(c) = parse_cover(cover) else { return ptr::null_mut() };
    out_cover(cover::render(&c, str_arg(notebook).map(cover::seed_of).unwrap_or(0), width, title.units()))
}

/// Finishes a photo cover from its picture (opaque RGBA, no padding), cropped by the caller.
#[no_mangle]
pub unsafe extern "C" fn nt_cover_render_photo(cover: *const c_char, pixels: *const u8, width: usize, height: usize, title: NtTitleSize) -> *mut NtCoverImage {
    let Some(c) = parse_cover(cover) else { return ptr::null_mut() };
    if pixels.is_null() || width > 4096 || height > 4096 {
        set_error("invalid argument");
        return ptr::null_mut();
    }
    out_cover(cover::render_photo(&c, std::slice::from_raw_parts(pixels, width * height * 4), width, title.units()))
}

#[no_mangle]
pub unsafe extern "C" fn nt_cover_image_free(image: *mut NtCoverImage) {
    if !image.is_null() {
        drop(Box::from_raw(image as *mut CoverBox));
    }
}

/// Appends a page; returns its id.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_add_page(nb: *mut NtNotebook, template: u32) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    out_string((*nb).nb.add_page(PageTemplate::from_index(template)))
}

/// Inserts a page after `after` (NULL: at the start). `template` < 0 copies
/// the template of the page before. Returns the new page id.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_add_page_after(nb: *mut NtNotebook, after: *const c_char, template: i32) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let t = (template >= 0).then(|| PageTemplate::from_index(template as u32));
    out_string((*nb).nb.add_page_after(str_arg(after), t))
}

/// Moves a page to `index` among the visible pages.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_move_page(nb: *mut NtNotebook, page: *const c_char, index: usize) -> bool {
    if nb.is_null() { return false; }
    str_arg(page).is_some_and(|p| (*nb).nb.move_page(p, index))
}

/// Copies a page and its strokes right after it. Returns the new page id or NULL.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_duplicate_page(nb: *mut NtNotebook, page: *const c_char) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    match str_arg(page).and_then(|p| (*nb).nb.duplicate_page(p)) {
        Some(id) => out_string(id),
        None => ptr::null_mut(),
    }
}

/// Sets the paper of a page (NULL: every page). Color 0xRRGGBBAA, spacing 0 = default.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_set_paper(
    nb: *mut NtNotebook,
    page: *const c_char,
    width: f32,
    height: f32,
    color: u32,
    spacing: f32,
) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.set_paper(str_arg(page), Paper { width, height, color: Color(color), spacing })
}

/// Inserts one page per document page after `after` (NULL: first). `sizes`
/// holds `count` width,height pairs in points; `asset` is the package-relative
/// path of the document (e.g. "assets/<id>.pdf"). Returns the first new page id.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_insert_document_pages(
    nb: *mut NtNotebook,
    after: *const c_char,
    asset: *const c_char,
    sizes: *const f32,
    count: usize,
) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let Some(asset) = str_arg(asset) else { return ptr::null_mut() };
    let sizes = points_arg(sizes, count);
    match (*nb).nb.insert_document_pages(str_arg(after), asset, &sizes).into_iter().next() {
        Some(id) => out_string(id),
        None => ptr::null_mut(),
    }
}

/// Turns a page with its ink by clockwise quarter turns (negative:
/// counterclockwise), or every page of the imported document it comes from.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_rotate_page(
    nb: *mut NtNotebook,
    page: *const c_char,
    quarter_turns: i32,
    whole_document: bool,
) -> bool {
    if nb.is_null() { return false; }
    str_arg(page).is_some_and(|p| (*nb).nb.rotate_page(p, quarter_turns, whole_document))
}

/// Page background for a paper.
#[no_mangle]
pub extern "C" fn nt_paper_mesh(template: u32, width: f32, height: f32, color: u32, spacing: f32) -> *mut NtMesh {
    let paper = Paper { width, height, color: Color(color), spacing }.clamped();
    out_mesh(mesh::paper_mesh(PageTemplate::from_index(template), &paper))
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_set_page_template(nb: *mut NtNotebook, page: *const c_char, template: u32) -> bool {
    if nb.is_null() { return false; }
    str_arg(page).is_some_and(|p| (*nb).nb.set_page_template(p, PageTemplate::from_index(template)))
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_delete_page(nb: *mut NtNotebook, page: *const c_char) -> bool {
    if nb.is_null() { return false; }
    str_arg(page).is_some_and(|p| (*nb).nb.delete_page(p))
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_undo(nb: *mut NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.undo()
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_redo(nb: *mut NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.redo()
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_can_undo(nb: *const NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.can_undo()
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_can_redo(nb: *const NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.can_redo()
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_begin_group(nb: *mut NtNotebook) {
    if nb.is_null() { return; }
    (*nb).nb.begin_group();
}

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_end_group(nb: *mut NtNotebook) {
    if nb.is_null() { return; }
    (*nb).nb.end_group();
}

/// Erases along the capsule (ax, ay)-(bx, by) with `radius`, in page coordinates.
#[no_mangle]
pub unsafe extern "C" fn nt_notebook_erase(
    nb: *mut NtNotebook,
    page: *const c_char,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    radius: f32,
    partial: bool,
) -> bool {
    if nb.is_null() { return false; }
    let Some(page) = str_arg(page) else { return false };
    (*nb).nb.erase(page, Eraser { a: (ax, ay), b: (bx, by), radius }, partial)
}

// MARK: - Live stroke

#[no_mangle]
pub unsafe extern "C" fn nt_stroke_begin(nb: *mut NtNotebook, page: *const c_char, s: NtStyle) -> bool {
    if nb.is_null() { return false; }
    str_arg(page).is_some_and(|p| (*nb).nb.begin_stroke(p, style(s)))
}

#[no_mangle]
pub unsafe extern "C" fn nt_stroke_add(nb: *mut NtNotebook, s: *const NtSample, count: usize) {
    if nb.is_null() { return; }
    (*nb).nb.add_samples(&samples(s, count));
}

/// Replaces the predicted samples drawn after the real ones (not stored).
#[no_mangle]
pub unsafe extern "C" fn nt_stroke_predict(nb: *mut NtNotebook, s: *const NtSample, count: usize) {
    if nb.is_null() { return; }
    (*nb).nb.set_predicted(&samples(s, count));
}

/// Commits the live stroke. Returns false if there was nothing to commit.
#[no_mangle]
pub unsafe extern "C" fn nt_stroke_end(nb: *mut NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.end_stroke().is_some()
}

/// Measure the committed, quantized stroke, excluding predictions and any input after a snap.
#[no_mangle]
pub unsafe extern "C" fn nt_stroke_end_measured(nb: *mut NtNotebook) -> f64 {
    if nb.is_null() { return 0.0; }
    let book = &mut (*nb).nb;
    let Some(id) = book.end_stroke() else { return -1.0 };
    let points = &book.document().strokes[&id].stroke.points;
    points.windows(2).map(|p| {
        let dx = f64::from(p[1].x - p[0].x);
        let dy = f64::from(p[1].y - p[0].y);
        dx.hypot(dy)
    }).sum()
}

/// Snaps the live stroke to the shape it resembles. False if it is not a shape.
#[no_mangle]
pub unsafe extern "C" fn nt_stroke_snap(nb: *mut NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.snap_active_stroke()
}

#[no_mangle]
pub unsafe extern "C" fn nt_stroke_cancel(nb: *mut NtNotebook) {
    if nb.is_null() { return; }
    (*nb).nb.cancel_stroke();
}

#[no_mangle]
pub unsafe extern "C" fn nt_stroke_active_mesh(nb: *const NtNotebook) -> *mut NtMesh {
    if nb.is_null() { return ptr::null_mut(); }
    out_mesh((*nb).nb.active_mesh())
}

// MARK: - Meshes

#[no_mangle]
pub unsafe extern "C" fn nt_notebook_page_mesh(nb: *mut NtNotebook, page: *const c_char) -> *mut NtMesh {
    if nb.is_null() { return ptr::null_mut(); }
    match str_arg(page) {
        Some(p) => out_mesh((*nb).nb.page_mesh(p)),
        None => out_mesh(Mesh::new()),
    }
}

/// Page background (edge, paper, template pattern) for a page of the given size.
#[no_mangle]
pub extern "C" fn nt_template_mesh(template: u32, width: f32, height: f32) -> *mut NtMesh {
    out_mesh(mesh::template_mesh(PageTemplate::from_index(template), width, height))
}

/// A ring (e.g. the eraser outline), color 0xRRGGBBAA.
#[no_mangle]
pub extern "C" fn nt_ring_mesh(cx: f32, cy: f32, radius: f32, width: f32, color: u32) -> *mut NtMesh {
    let mut m = Mesh::new();
    m.ring(cx, cy, radius, width, Color(color).packed_le());
    m.set_depth(0.0);
    out_mesh(m)
}

// MARK: - Selection

unsafe fn points_arg(xy: *const f32, count: usize) -> Vec<(f32, f32)> {
    if xy.is_null() || count == 0 {
        return Vec::new();
    }
    std::slice::from_raw_parts(xy, count * 2).chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

/// Selects what is mostly inside the lasso polygon (`count` x,y pairs), or with
/// `extend` adds it to the selection. Returns how many are selected.
#[no_mangle]
pub unsafe extern "C" fn nt_select_lasso(nb: *mut NtNotebook, page: *const c_char, xy: *const f32, count: usize, extend: bool) -> usize {
    if nb.is_null() { return 0; }
    let Some(page) = str_arg(page) else { return 0 };
    (*nb).nb.select_lasso(page, &points_arg(xy, count), extend)
}

/// Selects the topmost stroke or text box within `radius` of a point, or with
/// `extend` adds it to the selection or takes it out. False if there is none.
#[no_mangle]
pub unsafe extern "C" fn nt_select_at(nb: *mut NtNotebook, page: *const c_char, x: f32, y: f32, radius: f32, extend: bool) -> bool {
    if nb.is_null() { return false; }
    str_arg(page).is_some_and(|page| (*nb).nb.select_at(page, (x, y), radius, extend))
}

/// Selects a table, also one covered by something else.
#[no_mangle]
pub unsafe extern "C" fn nt_select_table(nb: *mut NtNotebook, table: *const c_char, itself: bool, ink: bool) -> bool {
    if nb.is_null() { return false; }
    let nb = &mut (*nb).nb;
    str_arg(table).is_some_and(|t| match (itself, ink) {
        (true, false) => nb.select_table(t),
        (true, true) => nb.select_table_with_ink(t),
        (false, true) => nb.select_ink_of_table(t),
        (false, false) => false,
    })
}

#[no_mangle]
pub unsafe extern "C" fn nt_selection_clear(nb: *mut NtNotebook) {
    if nb.is_null() { return; }
    (*nb).nb.clear_selection();
}

#[no_mangle]
pub unsafe extern "C" fn nt_selection_count(nb: *const NtNotebook) -> usize {
    if nb.is_null() { return 0; }
    (*nb).nb.selection_count()
}

/// Page id of the selection, or NULL.
#[no_mangle]
pub unsafe extern "C" fn nt_selection_page(nb: *const NtNotebook) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    match (*nb).nb.selection_page() {
        Some(p) => out_string(p.to_owned()),
        None => ptr::null_mut(),
    }
}

/// Bounds before the live transform: out[0..4] = min x, min y, max x, max y.
#[no_mangle]
pub unsafe extern "C" fn nt_selection_bounds(nb: *const NtNotebook, out: *mut f32) -> bool {
    if nb.is_null() { return false; }
    match (*nb).nb.selection_bounds() {
        Some(r) if !out.is_null() => {
            let o = std::slice::from_raw_parts_mut(out, 4);
            o.copy_from_slice(&[r.min_x, r.min_y, r.max_x, r.max_y]);
            true
        }
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn nt_selection_set_transform(nb: *mut NtNotebook, a: f32, b: f32, c: f32, d: f32, tx: f32, ty: f32) {
    if nb.is_null() { return; }
    (*nb).nb.set_selection_transform(Affine { a, b, c, d, tx, ty });
}

#[no_mangle]
pub unsafe extern "C" fn nt_selection_mesh(nb: *mut NtNotebook) -> *mut NtMesh {
    if nb.is_null() { return ptr::null_mut(); }
    out_mesh((*nb).nb.selection_mesh())
}

/// Frame and handles; `zoom` = screen points per page point.
#[no_mangle]
pub unsafe extern "C" fn nt_selection_outline_mesh(nb: *const NtNotebook, zoom: f32) -> *mut NtMesh {
    if nb.is_null() { return ptr::null_mut(); }
    out_mesh((*nb).nb.selection_outline_mesh(zoom))
}

#[no_mangle]
pub unsafe extern "C" fn nt_selection_commit(nb: *mut NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.commit_selection_transform()
}

#[no_mangle]
pub unsafe extern "C" fn nt_selection_delete(nb: *mut NtNotebook) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.delete_selection()
}

#[no_mangle]
pub unsafe extern "C" fn nt_selection_recolor(nb: *mut NtNotebook, color: u32) -> bool {
    if nb.is_null() { return false; }
    (*nb).nb.recolor_selection(Color(color))
}

/// Selected strokes as JSON for the clipboard, or NULL.
#[no_mangle]
pub unsafe extern "C" fn nt_selection_copy(nb: *mut NtNotebook) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    match (*nb).nb.selection_json() {
        Some(j) => out_string(j),
        None => ptr::null_mut(),
    }
}

/// Pastes clipboard JSON centred at (x, y) on a page and selects it. Returns how many things.
#[no_mangle]
pub unsafe extern "C" fn nt_selection_paste(nb: *mut NtNotebook, page: *const c_char, json: *const c_char, x: f32, y: f32) -> usize {
    if nb.is_null() { return 0; }
    match (str_arg(page), str_arg(json)) {
        (Some(p), Some(j)) => (*nb).nb.paste_json(p, j, (x, y)),
        _ => 0,
    }
}

// MARK: - Text

unsafe fn text_arg(text: *const c_char) -> Option<TextBox> {
    str_arg(text).and_then(|t| serde_json::from_str(t).ok())
}

/// Adds a text box to the page it names, as in the notebook's JSON but without
/// `id`. Returns the new id, or NULL.
#[no_mangle]
pub unsafe extern "C" fn nt_text_add(nb: *mut NtNotebook, text: *const c_char) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    match text_arg(text).and_then(|t| (*nb).nb.add_text(t)) {
        Some(id) => out_string(id),
        None => ptr::null_mut(),
    }
}

/// Sets frame and content of the text box with the given `id`. False if nothing changed.
#[no_mangle]
pub unsafe extern "C" fn nt_text_update(nb: *mut NtNotebook, text: *const c_char) -> bool {
    if nb.is_null() { return false; }
    text_arg(text).is_some_and(|t| (*nb).nb.update_text(t))
}

#[no_mangle]
pub unsafe extern "C" fn nt_text_delete(nb: *mut NtNotebook, id: *const c_char) -> bool {
    if nb.is_null() { return false; }
    str_arg(id).is_some_and(|id| (*nb).nb.delete_text(id))
}

/// Ids of the selected text boxes, as a JSON list.
#[no_mangle]
pub unsafe extern "C" fn nt_selection_texts(nb: *const NtNotebook) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    out_string(serde_json::to_string((*nb).nb.selection_text_ids()).unwrap_or_default())
}

// MARK: - Tables

/// Reads JSON; None also for NULL.
unsafe fn json_arg<T: serde::de::DeserializeOwned>(p: *const c_char) -> Option<T> {
    str_arg(p).and_then(|s| serde_json::from_str(s).ok())
}

fn out_id(id: Option<String>) -> *mut c_char {
    id.map_or(ptr::null_mut(), out_string)
}

fn axis_of(columns: bool) -> AxisKind {
    if columns { AxisKind::Column } else { AxisKind::Row }
}

/// `[row, column]` in JSON.
type CellArg = (String, String);

fn cell_id(c: &CellArg) -> (&str, &str) {
    (&c.0, &c.1)
}

/// The tables of a page (NULL: all of them) as they are drawn, in a language.
#[no_mangle]
pub unsafe extern "C" fn nt_tables_json(nb: *const NtNotebook, page: *const c_char, locale: *const c_char) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let tables = (*nb).nb.tables(str_arg(page), &json_arg(locale).unwrap_or_default());
    out_string(serde_json::to_string(&tables).unwrap_or_default())
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_add(nb: *mut NtNotebook, page: *const c_char, x: f32, y: f32, width: f32, rows: usize, columns: usize, name: *const c_char) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let (Some(page), Some(name)) = (str_arg(page), str_arg(name)) else { return ptr::null_mut() };
    out_id((*nb).nb.add_table(page, (x, y), width, rows, columns, name))
}

/// Returns the name it got.
#[no_mangle]
pub unsafe extern "C" fn nt_table_rename(nb: *mut NtNotebook, table: *const c_char, name: *const c_char) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let (Some(table), Some(name)) = (str_arg(table), str_arg(name)) else { return ptr::null_mut() };
    out_id((*nb).nb.rename_table(table, name))
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_set_size(nb: *mut NtNotebook, table: *const c_char, size: i32) -> bool {
    if nb.is_null() { return false; }
    str_arg(table).is_some_and(|t| (*nb).nb.set_table_size(t, size))
}

/// How many formulas of other tables read some, given as a JSON list of ids.
#[no_mangle]
pub unsafe extern "C" fn nt_table_readers(nb: *const NtNotebook, tables: *const c_char) -> usize {
    if nb.is_null() { return 0; }
    let tables: Vec<String> = str_arg(tables).and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    (*nb).nb.document().tables.readers_of(&tables)
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_delete(nb: *mut NtNotebook, table: *const c_char) -> bool {
    if nb.is_null() { return false; }
    str_arg(table).is_some_and(|t| (*nb).nb.delete_table(t))
}

/// Returns the ids of the new lines as a JSON list.
#[no_mangle]
pub unsafe extern "C" fn nt_table_insert(nb: *mut NtNotebook, table: *const c_char, columns: bool, beside: *const c_char, after: bool, count: usize) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let ids = str_arg(table).map(|t| (*nb).nb.insert_lines(t, axis_of(columns), str_arg(beside).map(|l| (l, after)), count));
    out_string(serde_json::to_string(&ids.unwrap_or_default()).unwrap_or_default())
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_remove(nb: *mut NtNotebook, table: *const c_char, columns: bool, lines: *const c_char) -> bool {
    if nb.is_null() { return false; }
    let (Some(table), Some(lines)) = (str_arg(table), json_arg::<Vec<String>>(lines)) else { return false };
    (*nb).nb.delete_lines(table, axis_of(columns), &lines.iter().map(|l| &**l).collect::<Vec<_>>())
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_move(nb: *mut NtNotebook, table: *const c_char, columns: bool, line: *const c_char, to: usize) -> bool {
    if nb.is_null() { return false; }
    let (Some(table), Some(line)) = (str_arg(table), str_arg(line)) else { return false };
    (*nb).nb.move_line(table, axis_of(columns), line, to)
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_set_line_size(nb: *mut NtNotebook, table: *const c_char, columns: bool, line: *const c_char, size: i32) -> bool {
    if nb.is_null() { return false; }
    let (Some(table), Some(line)) = (str_arg(table), str_arg(line)) else { return false };
    (*nb).nb.set_line_size(table, axis_of(columns), line, size)
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_set_line_sizes(nb: *mut NtNotebook, table: *const c_char, columns: bool, sizes: *const c_char) -> bool {
    if nb.is_null() { return false; }
    let (Some(table), Some(sizes)) = (str_arg(table), json_arg::<Vec<(String, i32)>>(sizes)) else { return false };
    (*nb).nb.set_line_sizes(table, axis_of(columns), &sizes.iter().map(|(l, s)| (&**l, *s)).collect::<Vec<_>>())
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_room(nb: *const NtNotebook, table: *const c_char) -> f32 {
    if nb.is_null() { return 0.0; }
    str_arg(table).map_or(0.0, |t| (*nb).nb.table_room(t))
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_set_sections(nb: *mut NtNotebook, table: *const c_char, columns: bool, headers: usize, footers: usize) -> bool {
    if nb.is_null() { return false; }
    str_arg(table).is_some_and(|t| (*nb).nb.set_sections(t, axis_of(columns), headers, footers))
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_write(nb: *mut NtNotebook, table: *const c_char, cells: *const c_char, locale: *const c_char) -> bool {
    if nb.is_null() { return false; }
    let (Some(table), Some(cells)) = (str_arg(table), json_arg::<Vec<(String, String, String)>>(cells)) else { return false };
    let cells: Vec<_> = cells.iter().map(|(r, c, text)| ((&**r, &**c), &**text)).collect();
    (*nb).nb.set_cells(table, &cells, &json_arg(locale).unwrap_or_default())
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_input(nb: *const NtNotebook, table: *const c_char, row: *const c_char, column: *const c_char, locale: *const c_char) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let (Some(table), Some(row), Some(column)) = (str_arg(table), str_arg(row), str_arg(column)) else { return ptr::null_mut() };
    out_id((*nb).nb.cell_input(table, (row, column), &json_arg::<Locale>(locale).unwrap_or_default()))
}

/// How a cell would look with a text in it, as JSON; NULL if it is not there.
#[no_mangle]
pub unsafe extern "C" fn nt_table_look(nb: *const NtNotebook, table: *const c_char, row: *const c_char, column: *const c_char, text: *const c_char, locale: *const c_char) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let (Some(table), Some(row), Some(column), Some(text)) = (str_arg(table), str_arg(row), str_arg(column), str_arg(text)) else { return ptr::null_mut() };
    let look = (*nb).nb.cell_look(table, (row, column), text, &json_arg::<Locale>(locale).unwrap_or_default());
    out_id(look.and_then(|l| serde_json::to_string(&l).ok()))
}

/// The functions of formulas as a JSON list of [name in English, name in a language].
#[no_mangle]
pub unsafe extern "C" fn nt_table_functions(locale: *const c_char) -> *mut c_char {
    let is_italian = json_arg::<Locale>(locale).unwrap_or_default().is_italian();
    let names: Vec<[&str; 2]> = FUNCTIONS.iter().map(|&(_, en, it, ..)| [en, if is_italian { it } else { en }]).collect();
    out_string(serde_json::to_string(&names).unwrap_or_default())
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_reference(nb: *const NtNotebook, from: *const c_char, table: *const c_char, corners: *const c_char) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let (Some(from), Some(table), Some(corners)) = (str_arg(from), str_arg(table), json_arg::<Vec<CellArg>>(corners)) else { return ptr::null_mut() };
    out_id(corners.first().and_then(|c| (*nb).nb.cell_reference(from, table, cell_id(c), corners.get(1).map(cell_id))))
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_fill(nb: *mut NtNotebook, table: *const c_char, from: *const c_char, to: *const c_char) -> bool {
    if nb.is_null() { return false; }
    let (Some(table), Some(from), Some(to)) = (str_arg(table), json_arg::<CellArg>(from), json_arg::<Vec<CellArg>>(to)) else { return false };
    (*nb).nb.fill_cells(table, cell_id(&from), &to.iter().map(cell_id).collect::<Vec<_>>())
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_copy(nb: *const NtNotebook, table: *const c_char, rows: *const c_char, columns: *const c_char) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    let (Some(table), Some(rows), Some(columns)) = (str_arg(table), json_arg::<Vec<String>>(rows), json_arg::<Vec<String>>(columns)) else { return ptr::null_mut() };
    let rows: Vec<&str> = rows.iter().map(|s| &**s).collect();
    let columns: Vec<&str> = columns.iter().map(|s| &**s).collect();
    (*nb).nb.copy_cells(table, &rows, &columns).map_or(ptr::null_mut(), out_string)
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_paste(nb: *mut NtNotebook, table: *const c_char, at: *const c_char, json: *const c_char, is_cut: bool) -> bool {
    if nb.is_null() { return false; }
    let (Some(table), Some(at), Some(json)) = (str_arg(table), json_arg::<CellArg>(at), str_arg(json)) else { return false };
    (*nb).nb.paste_cells(table, cell_id(&at), json, is_cut)
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_set_style(nb: *mut NtNotebook, table: *const c_char, cells: *const c_char, style: *const c_char) -> bool {
    if nb.is_null() { return false; }
    let (Some(table), Some(cells)) = (str_arg(table), json_arg::<Vec<CellArg>>(cells)) else { return false };
    let style = json_arg::<CellStyle>(style);
    (*nb).nb.set_cell_style(table, &cells.iter().map(cell_id).collect::<Vec<_>>(), style)
}

#[no_mangle]
pub unsafe extern "C" fn nt_table_set_column_style(nb: *mut NtNotebook, table: *const c_char, column: *const c_char, style: *const c_char) -> bool {
    if nb.is_null() { return false; }
    let (Some(table), Some(column), Some(style)) = (str_arg(table), str_arg(column), json_arg::<CellStyle>(style)) else { return false };
    (*nb).nb.set_column_style(table, column, style)
}

/// Ids of the selected tables, as a JSON list.
#[no_mangle]
pub unsafe extern "C" fn nt_selection_tables(nb: *const NtNotebook) -> *mut c_char {
    if nb.is_null() { return ptr::null_mut(); }
    out_string(serde_json::to_string((*nb).nb.selection_table_ids()).unwrap_or_default())
}

/// Constant-width polyline (dash 0 = solid), e.g. the lasso path.
#[no_mangle]
pub unsafe extern "C" fn nt_polyline_mesh(xy: *const f32, count: usize, width: f32, dash: f32, gap: f32, color: u32) -> *mut NtMesh {
    let mut m = Mesh::new();
    m.dashed_polyline(&points_arg(xy, count), width, dash, gap, Color(color).packed_le());
    out_mesh(m)
}

/// A stroke that belongs to no notebook, as it would be drawn on a page (samples of a tool).
#[no_mangle]
pub unsafe extern "C" fn nt_stroke_mesh(s: *const NtSample, count: usize, look: NtStyle) -> *mut NtMesh {
    let mut b = StrokeBuilder::new();
    for s in samples(s, count) {
        b.add(&s);
    }
    let mut m = mesh::tessellate_stroke(&b.finish(), &style(look));
    m.set_layer(mesh::LAYER_PEN);
    out_mesh(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_commit_tracks_the_stored_path() {
        let dir = std::env::temp_dir().join(format!("notation-length-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = CString::new(dir.join("Test.notation").to_str().unwrap()).unwrap();
        unsafe {
            let nb = nt_notebook_create(path.as_ptr(), c"dev".as_ptr(), c"id".as_ptr(), c"Test".as_ptr(), 0);
            assert!(!nb.is_null());
            let page = CString::new((*nb).nb.page_ids()[0].clone()).unwrap();
            let begin = || assert!(nt_stroke_begin(nb, page.as_ptr(), NtStyle { tool: 5, color: 255, width: 2.0, dash: 0, flags: 0 }));
            let sample = |y| NtSample { x: 10.0, y, pressure: 0.0, altitude: 1.1, azimuth: 0.0, timestamp: 1.0 };
            begin();
            assert_eq!(nt_stroke_end_measured(nb), -1.0);
            begin();
            nt_stroke_add(nb, &sample(10.0), 1);
            assert_eq!(nt_stroke_end_measured(nb), 0.0);
            for snap in [false, true] {
                begin();
                nt_stroke_add(nb, [sample(10.0), sample(60.0)].as_ptr(), 2);
                nt_stroke_predict(nb, &sample(160.0), 1);
                if snap { assert!(nt_stroke_snap(nb)); }
                nt_stroke_add(nb, &sample(110.0), 1);
                assert_eq!(nt_stroke_end_measured(nb), if snap { 50.0 } else { 100.0 });
            }
            assert_eq!(nt_notebook_flush(nb), 0);
            nt_notebook_free(nb);
            let book = Notebook::open(&dir.join("Test.notation"), "dev").unwrap();
            let doc = book.document();
            let ends: Vec<_> = doc.page_strokes(doc.visible_pages().next().unwrap()).map(|s| s.points.last().unwrap().y).collect();
            assert_eq!(ends, [10.0, 110.0, 60.0]);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tables() {
        let dir = std::env::temp_dir().join(format!("notation-ffi-tables-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = CString::new(dir.to_str().unwrap()).unwrap();
        let c = |s: String| CString::new(s).unwrap();
        unsafe {
            let take = |p: *mut c_char| {
                assert!(!p.is_null());
                let s = CStr::from_ptr(p).to_str().unwrap().to_owned();
                nt_string_free(p);
                s
            };
            let nb = nt_notebook_create(path.as_ptr(), c"dev".as_ptr(), c"id".as_ptr(), c"Test".as_ptr(), 0);
            let page = c((*nb).nb.page_ids()[0].clone());
            let it = c"{\"language\":\"it\",\"decimal\":\",\",\"group\":\".\",\"date\":\"d/m/y\"}".as_ptr();
            let costs = c(take(nt_table_add(nb, page.as_ptr(), 40.0, 40.0, 300.0, 3, 2, c"Costi".as_ptr())));
            let sum = c(take(nt_table_add(nb, page.as_ptr(), 40.0, 200.0, 300.0, 1, 1, c"Costi".as_ptr())));
            assert!(nt_table_add(nb, page.as_ptr(), 0.0, 0.0, 1.0, 0, 1, c"x".as_ptr()).is_null());
            assert!(nt_table_write(nb, costs.as_ptr(), c"[[\"1\",\"0\",\"1,5\"],[\"2\",\"0\",\"2,5 €\"]]".as_ptr(), it));
            assert!(!nt_table_write(nb, costs.as_ptr(), c"[[1]]".as_ptr(), it));
            assert!(nt_table_write(nb, sum.as_ptr(), c"[[\"0\",\"0\",\"=SOMMA(Costi!A2:A3)\"]]".as_ptr(), it));
            assert_eq!(take(nt_table_rename(nb, costs.as_ptr(), c"Spese varie".as_ptr())), "Spese varie");
            assert_eq!(take(nt_table_input(nb, sum.as_ptr(), c"0".as_ptr(), c"0".as_ptr(), ptr::null())), "=SUM('Spese varie'!A2:A3)");
            assert_eq!(take(nt_table_reference(nb, sum.as_ptr(), costs.as_ptr(), c"[[\"2\",\"1\"],[\"1\",\"0\"]]".as_ptr())), "'Spese varie'!A2:B3");
            let look = take(nt_table_look(nb, sum.as_ptr(), c"0".as_ptr(), c"0".as_ptr(), c"='Spese varie'!A2*2".as_ptr(), it));
            assert!(look.contains("\"result\":\"3\"") && look.contains("\"start\":1,\"length\":16"), "{look}");
            assert!(take(nt_table_functions(it)).starts_with("[[\"SUM\",\"SOMMA\"]"));
            assert!(nt_select_table(nb, costs.as_ptr(), true, true) && !nt_select_table(nb, c"x".as_ptr(), true, false));
            assert!(nt_table_room(nb, costs.as_ptr()) > 0.0);
            assert!(nt_table_fill(nb, costs.as_ptr(), c"[\"1\",\"0\"]".as_ptr(), c"[[\"1\",\"1\"]]".as_ptr()));
            let cells = take(nt_table_copy(nb, costs.as_ptr(), c"[\"1\"]".as_ptr(), c"[\"1\"]".as_ptr()));
            assert!(!nt_table_paste(nb, costs.as_ptr(), c"[\"1\",\"1\"]".as_ptr(), c(cells).as_ptr(), false));
            assert!(nt_table_set_style(nb, costs.as_ptr(), c"[[\"1\",\"1\"]]".as_ptr(), c"{\"format\":\"percent\",\"bold\":true}".as_ptr()));
            assert!(nt_table_set_column_style(nb, costs.as_ptr(), c"0".as_ptr(), c"{\"format\":\"currency\"}".as_ptr()));
            let new: Vec<String> = serde_json::from_str(&take(nt_table_insert(nb, costs.as_ptr(), false, ptr::null(), false, 1))).unwrap();
            assert!(nt_table_move(nb, costs.as_ptr(), false, c(new[0].clone()).as_ptr(), 1));
            assert!(nt_table_set_sections(nb, costs.as_ptr(), false, 1, 1) && nt_table_set_size(nb, costs.as_ptr(), 1000));
            assert!(nt_table_set_line_size(nb, costs.as_ptr(), true, c"0".as_ptr(), 5000));
            assert!(nt_table_set_line_sizes(nb, costs.as_ptr(), true, c"[[\"0\",6000],[\"1\",6000]]".as_ptr()));
            assert!(nt_table_remove(nb, costs.as_ptr(), false, c(format!("[\"{}\"]", new[0])).as_ptr()));
            assert_eq!(nt_table_readers(nb, c(format!("[{:?}]", costs.to_str().unwrap())).as_ptr()), 1);
            let json: serde_json::Value = serde_json::from_str(&take(nt_tables_json(nb, page.as_ptr(), it))).unwrap();
            assert_eq!((&json[0]["name"], &json[0]["columns"][0]["size"], &json[0]["rows"][2]["role"]), (&"Spese varie".into(), &6000.into(), &"footer".into()));
            assert_eq!(json[0]["cells"][1], serde_json::json!({ "row": 1, "column": 1, "text": "150%", "align": "right", "bold": true }));
            // The last row is a total now, not one of what is added up.
            assert_eq!(json[1]["cells"][0]["text"], "1,50\u{a0}€");
            assert!(nt_select_at(nb, page.as_ptr(), 45.0, 45.0, 1.0, false));
            assert_eq!(take(nt_selection_tables(nb)), format!("[\"{}\"]", costs.to_str().unwrap()));
            assert!(nt_table_delete(nb, costs.as_ptr()) && !nt_table_delete(nb, costs.as_ptr()));
            nt_notebook_free(nb);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn null_notebook_handles_fail_closed() {
        unsafe {
            let nb = ptr::null_mut();
            assert!(nt_notebook_is_locked(nb));
            assert_eq!(nt_notebook_flush(nb), -1);
            assert_eq!(nt_notebook_reload(nb), -1);
            assert!(nt_notebook_info_json(nb).is_null());
            assert!(!nt_notebook_has_pending(nb));
            nt_notebook_set_favorite(nb, true);
            nt_notebook_free(nb);
        }
    }

    #[test]
    fn ffi_round_trip() {
        let dir = std::env::temp_dir().join(format!("notation-ffi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = CString::new(dir.join("A.notation").to_str().unwrap()).unwrap();
        unsafe {
            let nb = nt_notebook_create(path.as_ptr(), c"dev1".as_ptr(), c"id".as_ptr(), c"Title".as_ptr(), 1);
            assert!(!nb.is_null());
            let info = nt_notebook_info_json(nb);
            let json: serde_json::Value = serde_json::from_str(CStr::from_ptr(info).to_str().unwrap()).unwrap();
            nt_string_free(info);
            assert_eq!(json["title"], "Title");
            assert_eq!(json["pages"][0]["template"], "lined");
            let page = CString::new(json["pages"][0]["id"].as_str().unwrap()).unwrap();
            assert!(nt_stroke_begin(nb, page.as_ptr(), NtStyle { tool: 0, color: 0x000000ff, width: 2.0, dash: 0, flags: 0 }));
            let s = [
                NtSample { x: 10.0, y: 10.0, pressure: 0.2, altitude: 1.5, azimuth: 0.0, timestamp: 1.0 },
                NtSample { x: 50.0, y: 20.0, pressure: 0.2, altitude: 1.5, azimuth: 0.0, timestamp: 1.1 },
            ];
            nt_stroke_add(nb, s.as_ptr(), s.len());
            let m = nt_stroke_active_mesh(nb);
            assert!((*m).index_count > 0 && (*m).vertex_count > 0);
            nt_mesh_free(m);
            assert!(nt_stroke_end(nb));
            let m = nt_notebook_page_mesh(nb, page.as_ptr());
            assert!((*m).index_count > 0);
            assert_eq!(std::mem::size_of::<Vertex>(), 28);
            nt_mesh_free(m);
            let cover = c"{\"design\":\"seigaiha\",\"color\":\"#1f3f68\"}";
            assert!(nt_notebook_set_cover(nb, cover.as_ptr()));
            assert!(!nt_notebook_set_cover(nb, c"{".as_ptr()));
            let image = nt_cover_render(cover.as_ptr(), c"id".as_ptr(), 54, NtTitleSize { width: 0.0, height: 0.0 });
            assert_eq!(((*image).width, (*image).height), (54, 75));
            assert!((*image).title.vertical && *(*image).pixels.add(54 * 75 * 4 - 1) == 255);
            let root = CString::new(dir.join("root").to_str().unwrap()).unwrap();
            assert!(nt_library_change(root.as_ptr(), c"d".as_ptr(), c"[{\"type\":\"setFolderListed\",\"folder\":\"A/B\",\"listed\":true}]".as_ptr()));
            assert!(!nt_library_change(root.as_ptr(), c"d".as_ptr(), c"[{}]".as_ptr()));
            let folders = nt_library_folders_json(root.as_ptr());
            assert!(CStr::from_ptr(folders).to_str().unwrap().contains("\"path\":\"A/B\",\"listed\":true"));
            nt_string_free(folders);
            assert_eq!(nt_notebook_flush(nb), 0);
            let copy = CString::new(dir.join("copy.notation").to_str().unwrap()).unwrap();
            assert!(nt_package_merge(path.as_ptr(), copy.as_ptr()) && !nt_package_merge(root.as_ptr(), copy.as_ptr()));
            // A secure copy of it, read and locked again.
            let vault_id = nt_vault_create(c"password".as_ptr());
            let lock = nt_vault_lock_json(vault_id);
            let sealed = CString::new(dir.join("sealed.notation").to_str().unwrap()).unwrap();
            assert!(nt_package_convert(path.as_ptr(), sealed.as_ptr(), c"id2".as_ptr(), vault_id));
            let source = CString::new(dir.join("source").to_str().unwrap()).unwrap();
            std::fs::write(dir.join("source"), b"document").unwrap();
            assert!(nt_asset_add(sealed.as_ptr(), c"assets/a.pdf".as_ptr(), source.as_ptr()));
            let bytes = nt_asset_read(sealed.as_ptr(), c"assets/a.pdf".as_ptr());
            assert_eq!(std::slice::from_raw_parts((*bytes).data, (*bytes).count), b"document");
            nt_bytes_free(bytes);
            nt_vaults_lock();
            assert!(nt_notebook_summary_json(sealed.as_ptr()).is_null() && nt_vault_unlock(sealed.as_ptr(), c"other".as_ptr()).is_null());
            let about = nt_package_json(sealed.as_ptr());
            let json: serde_json::Value = serde_json::from_str(CStr::from_ptr(about).to_str().unwrap()).unwrap();
            assert!(json["id"] == "id2" && json["vault"] == CStr::from_ptr(vault_id).to_str().unwrap());
            nt_string_free(about);
            // Another one made secure while the vault is locked, and listed.
            assert!(nt_vault_can_protect(lock) && !nt_vault_can_protect(c"{}".as_ptr()));
            let left = CString::new(dir.join("left.notation").to_str().unwrap()).unwrap();
            assert!(nt_package_protect_locked(path.as_ptr(), left.as_ptr(), c"id3".as_ptr(), lock));
            let listed = nt_notebook_open_listed(left.as_ptr(), c"d".as_ptr());
            assert!(nt_notebook_is_locked(listed) && !nt_notebook_is_listing_old(listed) && !nt_notebook_update_listing(listed));
            nt_notebook_free(listed);
            nt_string_free(lock);
            nt_string_free(vault_id);
            let photo = nt_cover_render_photo(c"{\"design\":\"photo\"}".as_ptr(), (*image).pixels, 54, 75, NtTitleSize { width: 0.5, height: 0.3 });
            assert!(!photo.is_null());
            nt_cover_image_free(photo);
            nt_cover_image_free(image);
            assert!(nt_cover_render(c"{\"design\":\"?\"}".as_ptr(), ptr::null(), 54, NtTitleSize { width: 0.0, height: 0.0 }).is_null());
            let mut room = std::mem::zeroed();
            assert!(nt_cover_title_room(cover.as_ptr(), &mut room) && room.vertical && room.max_width > room.usual_width);
            assert!(!nt_cover_title_room(c"{}".as_ptr(), &mut room));
            assert_eq!(nt_notebook_flush(nb), 0);
            nt_notebook_free(nb);
            let summary = nt_notebook_summary_json(path.as_ptr());
            assert!(!summary.is_null());
            nt_string_free(summary);
            assert!(nt_notebook_open(c"/nonexistent/x".as_ptr(), c"d".as_ptr()).is_null());
            assert!(!CStr::from_ptr(nt_last_error()).to_bytes().is_empty());
        }
    }
}
